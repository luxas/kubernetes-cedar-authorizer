"""One-off: turns the Rust test table of test_is_authorized into the JSON of tests/data/authorize_cases.json.
Usage: extract_cases.py <authorizer.rs> > cases.json"""
import re, sys, json

src = open(sys.argv[1]).read()
start = src.index("let test_cases = vec![")
end = src.index("for (description, attrs, expected_resp) in test_cases")
body = src[start:end]

def split_top(s):
    out, depth, cur, instr = [], 0, "", False
    i = 0
    while i < len(s):
        c = s[i]
        if instr:
            cur += c
            if c == "\\": cur += s[i+1]; i += 1
            elif c == '"': instr = False
        elif c == '"': instr = True; cur += c
        elif c in "([{": depth += 1; cur += c
        elif c in ")]}": depth -= 1; cur += c
        elif c == "," and depth == 0: out.append(cur.strip()); cur = ""
        else: cur += c
        i += 1
    if cur.strip(): out.append(cur.strip())
    return out

def strip_comments(s):
    return re.sub(r"//[^\n]*", "", s)

def match_paren(s, i):
    """index of the paren closing the one at s[i]"""
    depth, instr = 0, False
    raw = None
    j = i
    while j < len(s):
        c = s[j]
        if raw:
            if s.startswith(raw, j): j += len(raw) - 1; raw = None
        elif instr:
            if c == "\\": j += 1
            elif c == '"': instr = False
        elif c == 'r' and re.match(r'r#+"', s[j:]):
            m = re.match(r'r(#+)"', s[j:]); raw = '"' + m.group(1); j += len(m.group(0)) - 1
        elif c == '"': instr = True
        elif c == "(": depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0: return j
        j += 1
    raise ValueError

# tuples start with `("` at line start (after spaces)
cases = []
pos = 0
for m in re.finditer(r'^\s*\("((?:[^"\\]|\\.)*)",\s*$', body, re.M):
    desc = m.group(1)
    open_i = m.group(0).index("(") + m.start()
    close_i = match_paren(body, open_i)
    tup = body[open_i+1:close_i]
    parts = split_top(strip_comments(tup))
    assert len(parts) == 3, (desc, len(parts))
    attrs_s, resp_s = parts[1], parts[2]
    groups = re.findall(r'\.with_group\("([^"]*)"\)', attrs_s)
    attrs_s = re.sub(r'\.with_group\("[^"]*"\)', "", attrs_s).replace(".build()", "").strip()
    cm = re.match(r'AttributesBuilder::(\w+)\((.*)\)\s*$', attrs_s, re.S)
    ctor, args = cm.group(1), split_top(cm.group(2))
    user = json.loads(args[0])
    verb = args[1].split("::")[1]
    verbmap = {"Any": "*", "DeleteCollection": "deletecollection", "ConstrainedImpersonate": "constrainedimpersonate"}
    verb = verbmap.get(verb, verb.lower())
    def star(a):
        if a.endswith("::Any"): return "*"
        return json.loads(re.search(r'Exact\(("(?:[^"\\]|\\.)*")', a).group(1))
    def empty(a):
        if a.endswith("::Any"): return ""
        return json.loads(re.search(r'Exact\(("(?:[^"\\]|\\.)*")', a).group(1))
    def sels(a):
        a = a.strip()
        if a == "None": return None
        out = []
        for sm in re.finditer(r'Selector::(\w+)\("([^"]*)",\s*vec!\[(.*?)\]\)', a, re.S):
            op = {"in_values": "In", "not_in_values": "NotIn"}[sm.group(1)]
            vals = re.findall(r'"((?:[^"\\]|\\.)*)"\.to_string\(\)', sm.group(3))
            out.append({"key": sm.group(2), "operator": op, "values": vals})
        for sm in re.finditer(r'Selector::exists\("([^"]*)"\)', a):
            out.append({"key": sm.group(1), "operator": "Exists"})
        return out
    spec = {"user": user}
    if groups: spec["groups"] = groups
    if ctor == "nonresource":
        spec["nonResourceAttributes"] = {"verb": verb, "path": star(args[2])}
    else:
        res = args[4]
        if res.endswith("::Any"): resource = "*"
        else:
            rm = re.search(r'resource: ("(?:[^"\\]|\\.)*")', res)
            resource = json.loads(rm.group(1))
            assert "ResourceOnly" in res, res
        ra = {"verb": verb, "group": star(args[2]), "version": star(args[3]),
              "resource": resource, "namespace": empty(args[5]), "name": empty(args[6])}
        if ctor == "resource_and_selectors":
            ls, fs = sels(args[7]), sels(args[8])
            if ls is not None: ra["labelSelector"] = {"requirements": ls}
            if fs is not None: ra["fieldSelector"] = {"requirements": fs}
        spec["resourceAttributes"] = ra
    expected = "allow" if "Response::allow()" in resp_s else "no_opinion" if "Response::no_opinion()" in resp_s else "conditional" if "Response::conditional" in resp_s else None
    assert expected, desc
    cases.append({"description": desc, "spec": spec, "expected": expected})
print(json.dumps(cases, indent=2))
sys.stderr.write(f"{len(cases)} cases\n")
