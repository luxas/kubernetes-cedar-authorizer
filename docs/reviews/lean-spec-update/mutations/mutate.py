import sys, subprocess, shutil, re, os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
MUT = {
 "1 swap Deny/NoOpinion precedence in ConditionsMap.evaluate": ("K8sAuthz/Spec/ConditionsMap.lean",
   "  if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .deny\n  else if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .noOpinion\n",
   "  if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .noOpinion\n  else if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .deny\n"),
 "2 today's Go order in the Allow effect (error before unevaluatable)": ("K8sAuthz/Spec/Evaluate.lean",
   "  else if m.allowConditions.any (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable) then\n    (.ofConditionsMap ⟨[], [], m.allowConditions.filter\n      (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable || (maybeEvaluateConditionFunc c).isError)⟩, 0)\n  else (.unconditional .noOpinion, m.allowConditions.countP (fun c => (maybeEvaluateConditionFunc c).isError))",
   "  else if m.allowConditions.any (fun c => (maybeEvaluateConditionFunc c).isError) then\n    (.unconditional .noOpinion, m.allowConditions.countP (fun c => (maybeEvaluateConditionFunc c).isError))\n  else if m.allowConditions.any (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable) then\n    (.ofConditionsMap ⟨[], [], m.allowConditions.filter\n      (fun c => (maybeEvaluateConditionFunc c).isUnevaluatable)⟩, 0)\n  else (.unconditional .noOpinion, 0)"),
 "3 childrenRefine: no cut after an unconditional Allow or Deny": ("K8sAuthz/Spec/Union.lean",
   "      ((child.containsUnconditionalAllowOrDeny = true ∧ inner = [(member.authorizerName, child)]) ∨\n       (child.containsUnconditionalAllowOrDeny = false ∧\n        ∃ tail, childrenRefine a d rest tail ∧ inner = (member.authorizerName, child) :: tail))",
   "      ((child.containsUnconditionalAllowOrDeny = true ∧ inner = [(member.authorizerName, child)]) ∨\n       (∃ tail, childrenRefine a d rest tail ∧ inner = (member.authorizerName, child) :: tail))"),
 "4 evaluateChild without the clamp": ("K8sAuthz/Spec/Union.lean",
   "    | some A => (guard A).evaluateConditions child d", "    | some A => A.evaluateConditions child d"),
 "5 buildUnion without the name check": ("K8sAuthz/Spec/ConditionsAwareDecision.lean",
   "  if !namesAreValid (inner.map (·.1)) then .unconditional (union inner).failureDecision\n  else match", "  match"),
 "6 plainRefinements accepts any map": ("K8sAuthz/Spec/Authorizer.lean",
   "      ∃ refined, x = .conditionsMap refined ∧ refined.Refines evaluateConditionFn m", "      ∃ refined, x = .conditionsMap refined"),
 "7 Sound.denyFaithful dropped from what the union must keep (firstNonNoOpinion takes the second first)": ("K8sAuthz/Spec/Union.lean",
   "  | member :: rest, a, d => firstNonNoOpinion (member.full a d) (unionFull rest a d)", "  | member :: rest, a, d => firstNonNoOpinion (unionFull rest a d) (member.full a d)"),
 "8 unionConditionsAwareAuthorize does not stop after an unconditional Allow or Deny": ("K8sAuthz/Spec/Union.lean",
   "    if (member.authorizer.conditionsAwareAuthorize a).containsUnconditionalAllowOrDeny then\n      [(member.authorizerName, member.authorizer.conditionsAwareAuthorize a)]\n    else\n      (member.authorizerName, member.authorizer.conditionsAwareAuthorize a) ::\n        unionConditionsAwareAuthorize rest a",
   "    (member.authorizerName, member.authorizer.conditionsAwareAuthorize a) ::\n        unionConditionsAwareAuthorize rest a"),
}
for name, (f, old, new) in MUT.items():
    shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
    s = open(f).read()
    if old not in s:
        print(f"[{name}] PATTERN NOT FOUND"); continue
    open(f, "w").write(s.replace(old, new, 1))
    out = subprocess.run(["lake", "build", "K8sAuthz"], capture_output=True, text=True)
    txt = out.stdout + out.stderr
    errs = re.findall(r"error: (K8sAuthz/[A-Za-z/]+\.lean):(\d+):", txt)
    files = []
    for fn, ln in errs:
        # find enclosing theorem
        lines = open(fn).read().split("\n")
        thm = "?"
        for i in range(int(ln)-1, -1, -1):
            m = re.match(r"^(theorem|def|example|abbrev)\s*([^\s:(]*)", lines[i])
            if m: thm = (m.group(2) or m.group(1)); break
        tag = f"{fn.split('K8sAuthz/')[1]}:{thm}"
        if tag not in files: files.append(tag)
    print(f"[{name}] rc={out.returncode} broke: {', '.join(files[:8]) if files else 'NOTHING'}")
shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
