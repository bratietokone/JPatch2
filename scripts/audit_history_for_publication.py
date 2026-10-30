#!/usr/bin/env python3
"""Redacted security audit of ALL reachable Git objects. Never print secret values."""
import collections, json, math, re, subprocess, sys

def git(*args):
    return subprocess.check_output(["git", *args], text=True, errors="replace")

records = git("rev-list", "--objects", "--all").splitlines()
objects, paths = [], {}
for row in records:
    oid, _, path = row.partition(" ")
    objects.append(oid)
    if path and oid not in paths:
        paths[oid] = path

patterns = [
    ("CRITICAL", "PRIVATE_KEY", re.compile(r"-----BEGIN (?:RSA |DSA |EC |OPENSSH |ENCRYPTED )?PRIVATE KEY-----")),
    ("CRITICAL", "GITHUB_TOKEN", re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9_]{30,}|github_pat_[A-Za-z0-9_]{20,})\b")),
    ("CRITICAL", "CLOUD_ACCESS_KEY", re.compile(r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b")),
    ("CRITICAL", "GITLAB_TOKEN", re.compile(r"\bglpat-[A-Za-z0-9_-]{18,}\b")),
    ("CRITICAL", "GOOGLE_API_KEY", re.compile(r"\bAIza[0-9A-Za-z_-]{30,}\b")),
    ("HIGH", "BEARER_TOKEN", re.compile(r"(?i)\bAuthorization\s*[:=]\s*['\"]?\s*Bearer\s+[A-Za-z0-9_.\-]{14,}")),
    ("HIGH", "GENERIC_SECRET_ASSIGNMENT", re.compile(r"(?i)\b(?:api[_\-\s]?key|token[_\-\s]?(?:secret|id)?|secret(?:_key)?|client_secret|password|passwd|smtp_password|cookie|auth[_\-\s]?header)\b\s*[:=]\s*['\"]?([A-Za-z0-9./+=_\-]{8,})")),
    ("REVIEW", "EMAIL", re.compile(r"[a-zA-Z0-9_.+\-]+@[a-zA-Z0-9.\-]+\.[a-zA-Z]{2,}")),
    ("REVIEW", "IPV4", re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")),
    ("REVIEW", "PRIVATE_NETWORK_URL", re.compile(r"(?i)\b(?:https?|ftp|sftp)://(?:localhost|127\.0\.0\.1|10\.\d+|192\.168\.|172\.(?:1[6-9]|2\d|3[01])\.)[\w\-.:/]*")),
    ("REVIEW", "ABSOLUTE_WINDOWS_PATH", re.compile(r"(?i)\b[A-Z]:\\(?:Users|Projects|Company|Internal|Dev|Work|JP[^\\\s]*)\\[^\s'\"<>{}|]+"))
]
def entropy(s):
    if not s: return 0
    counts=collections.Counter(s)
    return -sum((n/len(s))*math.log2(n/len(s)) for n in counts.values())
def allowed_public_token(v):
    v=v.lower()
    return (v in ("github_token","gh_token","your_token","your_password","placeholder","example_token")
            or v.startswith(("secrets.", "env.", "github.", "cargo_", "version", "http", "jpatch"))
            or re.fullmatch(r"[a-f0-9]{32,128}",v) is not None)

hits, types, blob_ct, byte_ct = [], collections.Counter(), 0, 0
p=subprocess.Popen(["git","cat-file","--batch"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
for oid in objects:
    p.stdin.write((oid+"\n").encode("ascii"));p.stdin.flush()
    head=p.stdout.readline().decode("ascii","replace").strip().split()
    if len(head)<3: continue
    obj_type, size=head[1],int(head[2])
    data=p.stdout.read(size)
    p.stdout.read(1)
    if obj_type!="blob": continue
    blob_ct+=1; byte_ct+=size
    if size>5_000_000 or b"\x00" in data[:8192]:continue
    try: body=data.decode("utf-8")
    except UnicodeDecodeError: body=data.decode("cp1251", errors="replace")
    name=paths.get(oid,"(unmapped)")
    for lineno,line in enumerate(body.splitlines(),1):
        if len(line)>2000:continue
        for sev,kind,pat in patterns:
            m=pat.search(line)
            if not m:continue
            if kind=="GENERIC_SECRET_ASSIGNMENT" and allowed_public_token(m.group(1)):continue
            hit={"severity":sev,"type":kind,"file":name,"blob":oid[:12],"line":lineno}
            hits.append(hit);types[kind]+=1
        for token in re.findall(r"(?<![A-Za-z0-9])[A-Za-z0-9_-]{36,96}(?![A-Za-z0-9])",line):
            if re.fullmatch(r"[a-fA-F0-9]{36,96}",token):continue
            if allowed_public_token(token):continue
            if re.search(r"[A-Z]",token) and re.search(r"[a-z]",token) and re.search(r"\d",token) and entropy(token)>=4.4:
                hits.append({"severity":"REVIEW","type":"HIGH_ENTROPY_STRING","file":name,"blob":oid[:12],"line":lineno})
                types["HIGH_ENTROPY_STRING"]+=1
p.stdin.close();p.stdout.close();p.wait()
unique={ (h["file"],h["blob"],h["line"],h["type"]):h for h in hits}
hits=list(unique.values())
high=[h for h in hits if h["severity"] in ("CRITICAL","HIGH")]
review=[h for h in hits if h["severity"]=="REVIEW"]
print("HISTORY_AUDIT objects=%d blobs=%d bytes=%d tracked_distinct_files=%d"%(len(objects),blob_ct,byte_ct,len(set(paths.values()))))
print("FINDING_COUNTS "+json.dumps(dict(types),ensure_ascii=False,sort_keys=True))
print("HIGH_RISK_FINDINGS "+json.dumps(high[:80],ensure_ascii=False))
print("REVIEW_FINDINGS "+json.dumps(review[:100],ensure_ascii=False))
print("TOTAL_REVIEW_FINDINGS",len(review))
