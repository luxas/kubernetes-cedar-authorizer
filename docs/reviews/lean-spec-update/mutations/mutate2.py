import subprocess, shutil, re, os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
def run(name, edits):
    shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
    for f, old, new in edits:
        s = open(f).read()
        assert old in s, (name, f, old[:50])
        open(f, "w").write(s.replace(old, new, 1))
    out = subprocess.run(["lake", "build", "K8sAuthz"], capture_output=True, text=True)
    txt = out.stdout + out.stderr
    tags = []
    for fn, ln in re.findall(r"error: (K8sAuthz/[A-Za-z/]+\.lean):(\d+):", txt):
        lines = open(fn).read().split("\n"); thm = "?"
        for i in range(int(ln)-1, -1, -1):
            m = re.match(r"^(theorem|def|example|abbrev)\s*([^\s:(]*)", lines[i])
            if m: thm = (m.group(2) or m.group(1)); break
        t = f"{fn.split('K8sAuthz/')[1]}:{thm}"
        if t not in tags: tags.append(t)
    print(f"[{name}] rc={out.returncode} broke: {', '.join(tags[:8]) if tags else 'NOTHING'}")

# 1, with the purely syntactic break of evaluate_mem_possibleDecisions repaired
run("1r swap Deny/NoOpinion precedence, evaluate_mem_possibleDecisions re-proved", [
 ("K8sAuthz/Spec/ConditionsMap.lean",
  "  if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .deny\n  else if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .noOpinion\n",
  "  if m.noOpinionConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .noOpinion\n  else if m.denyConditions.any (fun c => (evaluateConditionFn c).isTrue || (evaluateConditionFn c).isError) then .deny\n"),
 ("K8sAuthz/Proofs/ConditionsMap.lean",
  "  split\n  · rename_i h; simp [DecisionSet.has, ne_nil_of_any h]\n  · split\n    · simp [DecisionSet.has]\n    · split",
  "  split\n  · simp [DecisionSet.has]\n  · split\n    · rename_i h; simp [DecisionSet.has, ne_nil_of_any h]\n    · split"),
 ("K8sAuthz/Proofs/ConditionsMap.lean",
  "  obtain ⟨rfl, rfl⟩ := h\n  simp [evaluate]",
  "  obtain ⟨rfl, rfl⟩ := h\n  simp [evaluate]\n  try (split <;> rfl)"),
])
# 5, with the syntactic breaks of the two builder proofs repaired
run("5r buildUnion without the name check, builder proofs re-proved", [
 ("K8sAuthz/Spec/ConditionsAwareDecision.lean",
  "  if !namesAreValid (inner.map (·.1)) then .unconditional (union inner).failureDecision\n  else match", "  match"),
 ("K8sAuthz/Proofs/ConditionsAwareDecision.lean",
  "  unfold buildUnion\n  simp only [hnames, Bool.not_true, Bool.false_eq_true, ite_false]\n  split\n  · simp [good, wellFormed, isUnconditional]",
  "  unfold buildUnion\n  split\n  · simp [good, wellFormed, isUnconditional]"),
 ("K8sAuthz/Proofs/ConditionsAwareDecision.lean",
  "  unfold buildUnion\n  simp only [hnames, Bool.not_true, Bool.false_eq_true, ite_false]\n  split\n  · rename_i d hsome",
  "  unfold buildUnion\n  split\n  · rename_i d hsome"),
])
shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
