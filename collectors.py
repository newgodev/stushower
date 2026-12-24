#!/usr/bin/env python3
"""
Incremental, zero-duplication collectors for extra local AI sources ingested by stushower-core:
  - Cursor IDE (Cursor/User/globalStorage/state.vscdb, read-only)
  - Manus manual exports (~/Downloads/manus-*-getSessionV2*.json & custom dirs)
  - Grok (CLI ~/.grok/sessions/** + optional exported Grok conversation JSONs)

Writes normalized per-session JSON files into <extra_root>/<source>__<safe_id>.json
only when underlying files change, keeping steady-state scans near-instant.
"""
import datetime
import hashlib
import json
import math
import os
import re
import sqlite3
import subprocess
import time

COLLECTOR_VERSION = 1


def _estimate_tokens(text):
    if not text:
        return 0
    if not isinstance(text, str):
        text = str(text)
    n = len(text)
    if n == 0:
        return 0
    if n > 8000:
        sample = text[:4000] + text[-4000:]
        cjk = sum(1 for ch in sample if "\u4e00" <= ch <= "\u9fff" or "\u3000" <= ch <= "\u30ff")
        ratio = cjk / len(sample)
        return int(math.ceil(n * (ratio * 1.25 + (1.0 - ratio) * 0.27)))
    cjk = sum(1 for ch in text if "\u4e00" <= ch <= "\u9fff" or "\u3000" <= ch <= "\u30ff")
    return int(math.ceil(cjk * 1.25 + (n - cjk) * 0.27))


def _safe_id(raw):
    s = re.sub(r"[^A-Za-z0-9._-]+", "_", str(raw or "unknown")).strip("_")
    return s[:72] or "unknown"


def _to_unix_sec(ts):
    if ts is None:
        return None
    if isinstance(ts, (int, float)):
        v = float(ts)
        if v <= 0:
            return None
        if v > 1e12:
            v /= 1000.0
        elif v > 1e15:
            v /= 1e6
        return int(v)
    if isinstance(ts, str):
        s = ts.strip()
        if not s:
            return None
        if s.isdigit():
            return _to_unix_sec(int(s))
        try:
            dt = datetime.datetime.fromisoformat(s.replace("Z", "+00:00"))
            return int(dt.timestamp())
        except Exception:
            return None
    return None


def _file_sig(path):
    try:
        st = os.stat(path)
        return [int(st.st_mtime_ns), int(st.st_size)]
    except OSError:
        return None


def _write_json_if_changed(path, payload):
    raw = json.dumps(payload, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    h = hashlib.sha1(raw).hexdigest()
    if os.path.isfile(path):
        try:
            with open(path, "rb") as f:
                if hashlib.sha1(f.read()).hexdigest() == h:
                    return False
        except OSError:
            pass
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = f"{path}.{os.getpid()}.tmp"
    with open(tmp, "wb") as f:
        f.write(raw)
    for _ in range(5):
        try:
            os.replace(tmp, path)
            return True
        except PermissionError:
            time.sleep(0.03)
    try:
        os.remove(tmp)
    except OSError:
        pass
    return False


def _load_state(state_path):
    try:
        with open(state_path, "r", encoding="utf-8") as f:
            d = json.load(f)
        if isinstance(d, dict) and d.get("v") == COLLECTOR_VERSION:
            return d
    except Exception:
        pass
    return {"v": COLLECTOR_VERSION}


def _save_state(state_path, state):
    os.makedirs(os.path.dirname(state_path), exist_ok=True)
    tmp = f"{state_path}.{os.getpid()}.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(state, f, separators=(",", ":"))
    for _ in range(5):
        try:
            os.replace(tmp, state_path)
            break
        except PermissionError:
            time.sleep(0.03)


def _prune_stale(extra_root, prefix, keep_names):
    if not os.path.isdir(extra_root):
        return
    for name in os.listdir(extra_root):
        if name.startswith(prefix) and name.endswith(".json") and name not in keep_names:
            try:
                os.remove(os.path.join(extra_root, name))
            except OSError:
                pass


def _default_cursor_db():
    appdata = os.environ.get("APPDATA")
    if appdata:
        p = os.path.join(appdata, "Cursor", "User", "globalStorage", "state.vscdb")
        if os.path.isfile(p):
            return p
    home = os.path.expanduser("~")
    for cand in [
        os.path.join(home, "AppData", "Roaming", "Cursor", "User", "globalStorage", "state.vscdb"),
        os.path.join(home, "Library", "Application Support", "Cursor", "User", "globalStorage", "state.vscdb"),
        os.path.join(home, ".config", "Cursor", "User", "globalStorage", "state.vscdb"),
    ]:
        if os.path.isfile(cand):
            return cand
    return None


def collect_cursor(extra_root, state, cursor_db=None):
    """Extract Cursor IDE chats from state.vscdb incrementally & deduplicated by composerId+bubbleId."""
    db_path = cursor_db or _default_cursor_db()
    if not db_path or not os.path.isfile(db_path):
        return {"sessions": 0, "written": 0, "skipped": True}

    sig = [_file_sig(db_path), _file_sig(db_path + "-wal")]
    existing = [f for f in os.listdir(extra_root) if f.startswith("cursor__") and f.endswith(".json")] if os.path.isdir(extra_root) else []
    if state.get("cursor_db_sig") == sig and existing:
        return {"sessions": len(existing), "written": 0, "skipped": True}

    composers = {}
    try:
        uri = "file:" + db_path.replace("\\", "/") + "?mode=ro"
        con = sqlite3.connect(uri, uri=True, timeout=3.0)
        for k, v in con.execute("SELECT key, value FROM cursorDiskKV WHERE key LIKE 'composerData:%'"):
            cid = k[len("composerData:"):]
            if not cid or cid == "empty-state-draft" or not v:
                continue
            try:
                d = json.loads(v)
            except Exception:
                continue
            if not isinstance(d, dict):
                continue
            mc = d.get("modelConfig") or {}
            mname = mc.get("modelName") if isinstance(mc, dict) else None
            if not mname and isinstance(mc, dict):
                sm = mc.get("selectedModels")
                if isinstance(sm, list) and sm and isinstance(sm[0], dict):
                    mname = sm[0].get("modelId") or sm[0].get("name")
            composers[cid] = {
                "title": (d.get("name") or "").strip(),
                "created_at": _to_unix_sec(d.get("createdAt")),
                "updated_at": _to_unix_sec(d.get("lastUpdatedAt")),
                "model": (mname or "").strip(),
                "is_sub": bool(d.get("isSubagent") or cid.startswith("task-call-")),
                "bubbles": [],
                "seen_bids": set(),
            }
        try:
            for row in con.execute("SELECT composerId, name, createdAt, lastUpdatedAt FROM composerHeaders"):
                cid, name, cat, uat = row[0], row[1], row[2], row[3]
                if not cid or cid == "empty-state-draft":
                    continue
                if cid not in composers:
                    composers[cid] = {
                        "title": (name or "").strip(),
                        "created_at": _to_unix_sec(cat),
                        "updated_at": _to_unix_sec(uat),
                        "model": "",
                        "is_sub": cid.startswith("task-call-"),
                        "bubbles": [],
                        "seen_bids": set(),
                    }
                elif not composers[cid]["title"] and name:
                    composers[cid]["title"] = str(name).strip()
        except Exception:
            pass

        for k, v in con.execute("SELECT key, value FROM cursorDiskKV WHERE key LIKE 'bubbleId:%'"):
            if not v:
                continue
            parts = k.split(":", 2)
            if len(parts) < 3:
                continue
            cid, bid = parts[1], parts[2]
            if cid == "empty-state-draft":
                continue
            try:
                d = json.loads(v)
            except Exception:
                continue
            if not isinstance(d, dict):
                continue
            if cid not in composers:
                composers[cid] = {
                    "title": "",
                    "created_at": None,
                    "updated_at": None,
                    "model": "",
                    "is_sub": cid.startswith("task-call-"),
                    "bubbles": [],
                    "seen_bids": set(),
                }
            comp = composers[cid]
            real_bid = str(d.get("bubbleId") or bid)
            if real_bid in comp["seen_bids"]:
                continue
            comp["seen_bids"].add(real_bid)
            comp["bubbles"].append((real_bid, d))
        con.close()
    except Exception:
        return {"sessions": len(existing), "written": 0, "skipped": False, "err": True}

    keep = set()
    written = 0
    now_sec = int(time.time())
    for cid, comp in composers.items():
        if not comp["bubbles"]:
            continue
        parsed = []
        default_ts = comp["created_at"] or comp["updated_at"] or now_sec
        for bid, d in comp["bubbles"]:
            ts = _to_unix_sec(d.get("createdAt"))
            if ts is None:
                ti = d.get("timingInfo")
                if isinstance(ti, dict):
                    ts = _to_unix_sec(ti.get("clientEndTime") or ti.get("clientStartTime"))
            parsed.append((ts or default_ts, bid, d))
        parsed.sort(key=lambda x: (x[0], x[1]))

        events = []
        running_ctx = 0
        last_model = comp["model"] or "cursor-agent"
        first_ts = None
        last_ts = None
        title = comp["title"]

        for ts, _bid, d in parsed:
            if first_ts is None or ts < first_ts:
                first_ts = ts
            if last_ts is None or ts > last_ts:
                last_ts = ts
            bt = d.get("type")
            mi = d.get("modelInfo")
            mname = (mi.get("modelName") if isinstance(mi, dict) else None) or comp["model"] or last_model
            mname = str(mname or "cursor-agent").strip()
            if not mname or mname.lower() in ("default", "auto"):
                mname = "cursor-agent"
            model_key = mname if mname.lower().startswith("cursor:") else f"cursor:{mname}"
            last_model = mname

            txt = d.get("text") or ""
            if not title and bt == 1 and isinstance(txt, str) and txt.strip():
                title = " ".join(txt.strip().split())[:56]
            thk = d.get("thinking")
            thk_s = thk.get("text", "") if isinstance(thk, dict) else (thk if isinstance(thk, str) else "")

            tfd = d.get("toolFormerData")
            tool_calls = 0
            tool_params_tok = 0
            tool_result_tok = 0
            if isinstance(tfd, dict) and (tfd.get("name") or tfd.get("tool") or tfd.get("toolCallId")):
                tool_calls = 1
                params_s = tfd.get("rawArgs") or tfd.get("params") or ""
                if not isinstance(params_s, str):
                    params_s = json.dumps(params_s, ensure_ascii=False)
                tool_params_tok = min(_estimate_tokens(params_s[:120000]), 35000)
                res_s = tfd.get("result") or ""
                if not isinstance(res_s, str):
                    res_s = json.dumps(res_s, ensure_ascii=False)
                tool_result_tok = min(_estimate_tokens(res_s[:160000]), 45000)

            tc = d.get("tokenCount")
            exact_in = int(tc.get("inputTokens") or 0) if isinstance(tc, dict) else 0
            exact_out = int(tc.get("outputTokens") or 0) if isinstance(tc, dict) else 0
            cw = d.get("contextWindowStatusAtCreation")
            ctx_used = int(cw.get("tokensUsed") or 0) if isinstance(cw, dict) else 0

            in_tok = out_tok = cache_read = msgs = 0
            if exact_in > 0 or exact_out > 0:
                in_tok, out_tok, msgs = exact_in, exact_out, 1
                running_ctx = min(200_000, running_ctx + in_tok + out_tok)
            elif bt == 1:
                in_tok, msgs = _estimate_tokens(txt), 1
                if ctx_used > 0:
                    cache_read = max(0, ctx_used - in_tok)
                    running_ctx = ctx_used
                else:
                    running_ctx = min(200_000, running_ctx + in_tok)
            else:
                out_tok = _estimate_tokens(txt) + _estimate_tokens(thk_s) + tool_params_tok
                in_tok = tool_result_tok
                msgs = 1 if (txt or thk_s or tool_calls == 0) else 0
                if ctx_used > 0:
                    cache_read = max(0, ctx_used - in_tok)
                    running_ctx = ctx_used
                elif out_tok > 0 or tool_calls > 0:
                    cache_read = running_ctx
                    running_ctx = min(200_000, running_ctx + out_tok + in_tok)

            if in_tok == 0 and out_tok == 0 and cache_read == 0 and tool_calls == 0 and msgs == 0:
                continue
            events.append({
                "ts": ts, "m": model_key, "in": in_tok, "out": out_tok,
                "cr": cache_read, "cw": 0, "msgs": msgs, "tools": tool_calls,
            })

        if not events:
            continue
        clean_title = title or f"Cursor {cid[:8]}"
        if not clean_title.startswith("[Cursor]"):
            clean_title = f"[Cursor] {clean_title}"
        fname = f"cursor__{_safe_id(cid)}.json"
        keep.add(fname)
        payload = {
            "v": 1, "src": "cursor", "id": cid, "title": clean_title[:76],
            "sub": bool(comp["is_sub"]), "live": bool(last_ts and (now_sec - last_ts) < 180),
            "first": first_ts, "last": last_ts,
            "last_model": last_model if last_model.lower().startswith("cursor:") else f"cursor:{last_model}",
            "events": events,
        }
        if _write_json_if_changed(os.path.join(extra_root, fname), payload):
            written += 1

    _prune_stale(extra_root, "cursor__", keep)
    state["cursor_db_sig"] = sig
    return {"sessions": len(keep), "written": written, "skipped": False}


def _manus_event_text(ev):
    parts = []
    c = ev.get("content")
    if isinstance(c, str) and c:
        parts.append(c)
    cs = ev.get("contents")
    if isinstance(cs, list):
        for item in cs:
            if isinstance(item, dict):
                v = item.get("value") or item.get("text")
                if isinstance(v, str) and v:
                    parts.append(v)
            elif isinstance(item, str) and item:
                parts.append(item)
    return "\n".join(parts)


def collect_manus(extra_root, state, search_dirs=None):
    """Auto-detect Manus getSessionV2*.json exports and deduplicate by (session_id, event.id)."""
    home = os.path.expanduser("~")
    if search_dirs is None:
        search_dirs = [
            os.path.join(home, "Downloads"),
            os.path.join(home, "Documents", "manus_exports"),
            os.path.join(home, "Desktop"),
        ]
    candidates = []
    seen_paths = set()
    for d in search_dirs:
        if not d or not os.path.isdir(d):
            continue
        try:
            for name in os.listdir(d):
                low = name.lower()
                if not low.endswith(".json") or "getsessionfiles" in low:
                    continue
                if not ("manus" in low or "getsessionv2" in low):
                    continue
                p = os.path.join(d, name)
                if p not in seen_paths and os.path.isfile(p):
                    seen_paths.add(p)
                    sig = _file_sig(p)
                    if sig:
                        candidates.append([p, sig])
        except OSError:
            pass

    candidates.sort(key=lambda x: x[0].lower())
    existing = [f for f in os.listdir(extra_root) if f.startswith("manus__") and f.endswith(".json")] if os.path.isdir(extra_root) else []
    if state.get("manus_files_sig") == candidates and (existing or not candidates):
        return {"sessions": len(existing), "written": 0, "files": len(candidates), "skipped": True}

    sessions = {}
    for p, _sig in candidates:
        try:
            with open(p, "r", encoding="utf-8", errors="ignore") as f:
                obj = json.load(f)
        except Exception:
            continue
        if not isinstance(obj, dict):
            continue
        data = obj.get("data")
        if not isinstance(data, dict):
            continue
        sid = data.get("id")
        segs = data.get("segments")
        if not sid or not isinstance(segs, list):
            continue
        srec = sessions.setdefault(str(sid), {"id": str(sid), "title": "", "updated_at": 0, "task_mode": "", "events_by_id": {}})
        t = (data.get("title") or data.get("name") or "").strip()
        if t and len(t) >= len(srec["title"]):
            srec["title"] = t
        uat = _to_unix_sec(data.get("updatedAt")) or 0
        if uat > srec["updated_at"]:
            srec["updated_at"] = uat
        for seg in segs:
            if not isinstance(seg, dict):
                continue
            for ev in (seg.get("events") or []):
                if not isinstance(ev, dict):
                    continue
                eid = ev.get("id")
                if not eid:
                    eid = "h_" + hashlib.sha1(json.dumps(ev, sort_keys=True, ensure_ascii=False).encode("utf-8")).hexdigest()[:16]
                eid = str(eid)
                old = srec["events_by_id"].get(eid)
                if old is None or len(json.dumps(ev, ensure_ascii=False)) > len(json.dumps(old, ensure_ascii=False)):
                    srec["events_by_id"][eid] = ev
                tm = ev.get("taskMode") or ev.get("qualityMode")
                if isinstance(tm, str) and tm.lower() in ("max", "lite", "pro"):
                    if not srec["task_mode"] or tm.lower() == "max":
                        srec["task_mode"] = tm.lower()

    keep = set()
    written = 0
    for sid, srec in sessions.items():
        raw_evs = list(srec["events_by_id"].values())
        raw_evs.sort(key=lambda e: (_to_unix_sec(e.get("timestamp")) or 0, str(e.get("id") or "")))
        mode = srec["task_mode"]
        model_key = f"manus-{mode}" if mode in ("max", "lite", "pro") else "manus-agent"
        events = []
        running_ctx = 0
        first_ts = last_ts = None
        title = srec["title"]
        for ev in raw_evs:
            ts = _to_unix_sec(ev.get("timestamp"))
            if not ts:
                continue
            if first_ts is None or ts < first_ts:
                first_ts = ts
            if last_ts is None or ts > last_ts:
                last_ts = ts
            et = ev.get("type") or ""
            in_tok = out_tok = cache_read = msgs = tools = 0
            if et == "chat":
                txt = _manus_event_text(ev)
                if (ev.get("sender") or "").lower() == "user":
                    if not title and txt.strip():
                        title = " ".join(txt.strip().split())[:56]
                    in_tok, msgs = _estimate_tokens(txt), 1
                    running_ctx = min(160_000, running_ctx + in_tok)
                else:
                    out_tok, cache_read, msgs = _estimate_tokens(txt), running_ctx, 1
                    running_ctx = min(160_000, running_ctx + out_tok)
            elif et == "toolUsed":
                tools = 1
                brief = str(ev.get("brief") or "") + " " + str(ev.get("description") or "")
                arg_d = ev.get("argumentsDetail") or ev.get("detail") or ""
                if not isinstance(arg_d, str):
                    arg_d = json.dumps(arg_d, ensure_ascii=False)
                msg_d = ev.get("message") or ""
                if not isinstance(msg_d, str):
                    msg_d = json.dumps(msg_d, ensure_ascii=False)
                out_tok = _estimate_tokens(brief) + min(_estimate_tokens(arg_d[:60000]), 20000)
                in_tok = min(_estimate_tokens(msg_d[:120000]), 35000)
                cache_read = running_ctx
                running_ctx = min(160_000, running_ctx + out_tok + in_tok)
            elif et in ("planUpdate", "newPlanStep", "computerActivity", "cascadeJobDelivered"):
                txt = _manus_event_text(ev) or str(ev.get("brief") or ev.get("description") or "")
                if not txt and ev.get("tasks"):
                    txt = json.dumps(ev.get("tasks"), ensure_ascii=False)
                out_tok = _estimate_tokens(txt)
                if out_tok > 0:
                    cache_read = min(running_ctx, 32000)
                    running_ctx = min(160_000, running_ctx + out_tok)
            else:
                continue
            if in_tok == 0 and out_tok == 0 and cache_read == 0 and tools == 0 and msgs == 0:
                continue
            events.append({
                "ts": ts, "m": model_key, "in": in_tok, "out": out_tok,
                "cr": cache_read, "cw": 0, "msgs": msgs, "tools": tools,
            })
        if not events:
            continue
        clean_title = title or f"Manus {sid[:8]}"
        if not clean_title.startswith("[Manus]"):
            clean_title = f"[Manus] {clean_title}"
        fname = f"manus__{_safe_id(sid)}.json"
        keep.add(fname)
        payload = {
            "v": 1, "src": "manus", "id": sid, "title": clean_title[:76],
            "sub": False, "live": False, "first": first_ts, "last": last_ts,
            "last_model": model_key, "events": events,
        }
        if _write_json_if_changed(os.path.join(extra_root, fname), payload):
            written += 1

    _prune_stale(extra_root, "manus__", keep)
    state["manus_files_sig"] = candidates
    return {"sessions": len(keep), "written": written, "files": len(candidates), "skipped": False}


def _normalize_grok_model(raw):
    m = (raw or "").strip()
    if not m or m.lower() in ("auto", "default", "unknown"):
        return "grok-4"
    low = m.lower()
    if low == "build":
        return "grok-build"
    if not low.startswith("grok"):
        return f"grok-{m}"
    return m


def collect_grok(extra_root, state, grok_sessions_root=None, grok_exports_root=None):
    """Collect Grok CLI (~/.grok/sessions/**) and optional exported web conversations."""
    home = os.path.expanduser("~")
    cli_root = grok_sessions_root or os.path.join(home, ".grok", "sessions")
    keep = set()
    written = 0
    now_sec = int(time.time())

    cli_cache = state.setdefault("grok_cli_sig", {})
    cli_seen = 0
    if cli_root and os.path.isdir(cli_root):
        for dirpath, _dirnames, filenames in os.walk(cli_root):
            has_usage = "usage.json" in filenames
            has_upd = "updates.jsonl" in filenames
            if not has_usage and not has_upd:
                continue
            sid = os.path.basename(dirpath)
            if not sid:
                continue
            src_file = os.path.join(dirpath, "usage.json" if has_usage else "updates.jsonl")
            sig = _file_sig(src_file)
            fname = f"grok__cli_{_safe_id(sid)}.json"
            out_path = os.path.join(extra_root, fname)
            if cli_cache.get(sid) == sig and os.path.isfile(out_path):
                keep.add(fname)
                cli_seen += 1
                continue

            events = []
            first_ts = last_ts = None
            last_model = "grok-4.7-build"
            title = ""
            upd_path = os.path.join(dirpath, "updates.jsonl")
            if os.path.isfile(upd_path):
                try:
                    with open(upd_path, "r", encoding="utf-8", errors="ignore") as uf:
                        for i, line in enumerate(uf):
                            if i > 20:
                                break
                            if "user_message_chunk" in line:
                                o = json.loads(line)
                                txt = ((o.get("params") or {}).get("update") or {}).get("content", {}).get("text") or ""
                                if txt.strip():
                                    title = " ".join(txt.strip().split())[:52]
                                    break
                except Exception:
                    pass

            if has_usage:
                try:
                    with open(src_file, "r", encoding="utf-8", errors="ignore") as f:
                        uobj = json.load(f)
                    for t in (uobj.get("turns") or []):
                        ts = _to_unix_sec(t.get("endedAt") or uobj.get("updatedAt"))
                        if not ts:
                            continue
                        if first_ts is None or ts < first_ts:
                            first_ts = ts
                        if last_ts is None or ts > last_ts:
                            last_ts = ts
                        mu = t.get("modelUsage") or {}
                        items = list(mu.items()) if isinstance(mu, dict) and mu else [(t.get("primaryModelId"), t)]
                        for mid, mv in items:
                            mk = _normalize_grok_model(mid)
                            last_model = mk
                            t_in = int(mv.get("inputTokens") or 0)
                            t_cr = int(mv.get("cachedReadTokens") or 0)
                            t_cw = int(mv.get("cacheCreationTokens") or 0)
                            t_out = int(mv.get("outputTokens") or 0)
                            ticks = mv.get("costUsdTicks")
                            exact_cost = (float(ticks) / 1e10) if isinstance(ticks, (int, float)) and ticks > 0 else None
                            events.append({
                                "ts": ts, "m": mk, "in": max(0, t_in - t_cr), "out": t_out,
                                "cr": t_cr, "cw": t_cw, "msgs": 2,
                                "tools": max(0, int(mv.get("modelCalls") or 1) - 1), "cost": exact_cost,
                            })
                except Exception:
                    pass
            elif has_upd:
                prompt_max = {}
                cur_model = "grok-4.5"
                try:
                    with open(src_file, "r", encoding="utf-8", errors="ignore") as f:
                        for line in f:
                            try:
                                o = json.loads(line)
                            except Exception:
                                continue
                            ts = _to_unix_sec(o.get("timestamp"))
                            pr = o.get("params") or {}
                            upd = pr.get("update") or {}
                            m1, m2 = pr.get("_meta") or {}, upd.get("_meta") or {}
                            mid = m2.get("modelId") or m1.get("modelId")
                            if mid:
                                cur_model = _normalize_grok_model(mid)
                            tt = int(m1.get("totalTokens") or m2.get("totalTokens") or 0)
                            pid = str(m1.get("promptId") or m2.get("promptId") or m2.get("promptIndex") or f"t{(ts or 0) // 60}")
                            if tt > 0 and ts:
                                old = prompt_max.get(pid)
                                if old is None or tt > old[0]:
                                    prompt_max[pid] = (tt, ts, cur_model)
                except Exception:
                    pass
                prev_tot = 0
                for _pid, (tt, ts, mk) in sorted(prompt_max.items(), key=lambda kv: kv[1][1]):
                    if first_ts is None or ts < first_ts:
                        first_ts = ts
                    if last_ts is None or ts > last_ts:
                        last_ts = ts
                    last_model = mk
                    delta = max(0, tt - prev_tot)
                    cached = min(prev_tot, tt)
                    out_est = max(64, int(delta * 0.25))
                    prev_tot = tt
                    events.append({
                        "ts": ts, "m": mk, "in": max(0, delta - out_est), "out": out_est,
                        "cr": cached, "cw": 0, "msgs": 2, "tools": 0,
                    })

            if events:
                keep.add(fname)
                cli_seen += 1
                clean_title = title or f"Grok CLI {sid[:8]}"
                if not clean_title.startswith("[Grok]"):
                    clean_title = f"[Grok] {clean_title}"
                payload = {
                    "v": 1, "src": "grok", "id": f"cli_{sid}", "title": clean_title[:76],
                    "sub": False, "live": bool(last_ts and (now_sec - last_ts) < 180),
                    "first": first_ts, "last": last_ts, "last_model": last_model, "events": events,
                }
                if _write_json_if_changed(out_path, payload):
                    written += 1
                cli_cache[sid] = sig

    web_cache = state.setdefault("grok_web_sig", {})
    web_seen = 0
    if grok_exports_root and os.path.isdir(grok_exports_root):
        for name in os.listdir(grok_exports_root):
            if not name.endswith(".json") or name.startswith("_"):
                continue
            p = os.path.join(grok_exports_root, name)
            sig = _file_sig(p)
            if not sig:
                continue
            cid = name[:-5]
            fname = f"grok__web_{_safe_id(cid)}.json"
            out_path = os.path.join(extra_root, fname)
            if web_cache.get(cid) == sig and os.path.isfile(out_path):
                keep.add(fname)
                web_seen += 1
                continue
            try:
                with open(p, "r", encoding="utf-8", errors="ignore") as f:
                    d = json.load(f)
            except Exception:
                continue
            if not isinstance(d, dict):
                continue
            conv = d.get("conversation") or {}
            resps = d.get("responses") or []
            if not isinstance(resps, list) or not resps:
                web_cache[cid] = sig
                continue
            title = (conv.get("title") or "").strip() if isinstance(conv, dict) else ""
            seen_rids = set()
            ordered = []
            for r in resps:
                if not isinstance(r, dict):
                    continue
                rid = str(r.get("responseId") or "")
                if rid and rid in seen_rids:
                    continue
                if rid:
                    seen_rids.add(rid)
                ordered.append((_to_unix_sec(r.get("createTime")) or 0, rid, r))
            ordered.sort(key=lambda x: (x[0], x[1]))

            events = []
            running_ctx = 0
            first_ts = last_ts = None
            last_model = "grok-4"
            for ts, _rid, r in ordered:
                if not ts:
                    ts = _to_unix_sec(conv.get("createTime") or conv.get("modifyTime")) if isinstance(conv, dict) else None
                if not ts:
                    continue
                if first_ts is None or ts < first_ts:
                    first_ts = ts
                if last_ts is None or ts > last_ts:
                    last_ts = ts
                sender = (r.get("sender") or "").lower()
                msg = r.get("message") or ""
                thk = r.get("thinkingTrace") or ""
                raw_m = r.get("model") or ""
                mk = _normalize_grok_model(raw_m or last_model)
                if raw_m:
                    last_model = mk
                if sender == "human":
                    if not title and isinstance(msg, str) and msg.strip():
                        title = " ".join(msg.strip().split())[:52]
                    in_tok = _estimate_tokens(msg)
                    running_ctx = min(128_000, running_ctx + in_tok)
                    events.append({"ts": ts, "m": last_model, "in": in_tok, "out": 0, "cr": 0, "cw": 0, "msgs": 1, "tools": 0})
                else:
                    out_tok = _estimate_tokens(msg) + _estimate_tokens(thk)
                    tools = len(r.get("toolResponses") or [])
                    web_res = r.get("webSearchResults") or []
                    extra_in = min(_estimate_tokens(json.dumps(web_res[:8], ensure_ascii=False)), 6000) if web_res else 0
                    if web_res:
                        tools += 1
                    cache_read = running_ctx
                    running_ctx = min(128_000, running_ctx + out_tok + extra_in)
                    events.append({"ts": ts, "m": mk, "in": extra_in, "out": out_tok, "cr": cache_read, "cw": 0, "msgs": 1, "tools": tools})
            if events:
                keep.add(fname)
                web_seen += 1
                clean_title = title or f"Grok {cid[:8]}"
                if not clean_title.startswith("[Grok]"):
                    clean_title = f"[Grok] {clean_title}"
                payload = {
                    "v": 1, "src": "grok", "id": f"web_{cid}", "title": clean_title[:76],
                    "sub": False, "live": bool(last_ts and (now_sec - last_ts) < 180),
                    "first": first_ts, "last": last_ts, "last_model": last_model, "events": events,
                }
                if _write_json_if_changed(out_path, payload):
                    written += 1
            web_cache[cid] = sig

    _prune_stale(extra_root, "grok__", keep)
    return {"sessions": len(keep), "cli": cli_seen, "web": web_seen, "written": written}


def poll_grok_live_telemetry(out_path, min_interval_sec=300, extra_convs=0):
    now = time.time()
    if os.path.isfile(out_path):
        try:
            prev = json.load(open(out_path, "r", encoding="utf-8"))
            if (now - float(prev.get("ts", 0))) < min_interval_sec:
                return prev
        except Exception:
            pass
    local_tz = datetime.datetime.now().astimezone().tzinfo
    info = {
        "ts": int(now),
        "updated": datetime.datetime.now(local_tz).strftime("%Y-%m-%d %H:%M:%S"),
        "plan": "",
        "status": "local",
        "synced_convs": int(extra_convs or 0),
        "cli_usage": None,
    }
    grok_exe = os.path.expanduser(os.path.join("~", ".grok", "bin", "grok.exe" if os.name == "nt" else "grok"))
    if os.path.isfile(grok_exe):
        try:
            kwargs = {"capture_output": True, "timeout": 4}
            if os.name == "nt":
                kwargs["creationflags"] = 0x08000000
            r = subprocess.run([grok_exe, "usage", "--json"], **kwargs)
            if r.returncode == 0 and r.stdout.strip().startswith(b"{"):
                info["cli_usage"] = json.loads(r.stdout.decode("utf-8", "replace"))
                info["status"] = "cli_live"
        except Exception:
            pass
    _write_json_if_changed(out_path, info)
    return info


def run_all_collectors(extra_root, state_path, cursor_db=None, manus_dirs=None, grok_sessions_root=None, grok_exports_root=None, grok_live_out=None):
    os.makedirs(extra_root, exist_ok=True)
    state = _load_state(state_path)
    t0 = time.time()
    c_res = collect_cursor(extra_root, state, cursor_db=cursor_db)
    m_res = collect_manus(extra_root, state, search_dirs=manus_dirs)
    g_res = collect_grok(extra_root, state, grok_sessions_root=grok_sessions_root, grok_exports_root=grok_exports_root)
    _save_state(state_path, state)
    gl_res = None
    if grok_live_out:
        try:
            gl_res = poll_grok_live_telemetry(grok_live_out, extra_convs=int(g_res.get("sessions", 0)))
        except Exception:
            pass
    return {"cursor": c_res, "manus": m_res, "grok": g_res, "grok_live": gl_res, "sec": round(time.time() - t0, 3)}
