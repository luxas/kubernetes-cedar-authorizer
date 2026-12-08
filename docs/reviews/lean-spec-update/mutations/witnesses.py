"""For mutations 4, 5 and 6: apply the mutation to the spec only, then compile a witness file
that proves a statement of the spec (or a counterexample) false under the mutation. The same
witness must fail to compile on the unmutated spec. Run from the scratch directory run.sh sets up."""
import subprocess, shutil, os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
exec(open("mutate.py").read().split("for name, (f, old, new) in MUT.items():")[0])
for key, witness, target in [("4 ", "Witness4.lean", "K8sAuthz.Spec.Union"),
                             ("5 ", "Witness5.lean", "K8sAuthz.Spec.Union"),
                             ("6 ", "Witness6.lean", "K8sAuthz.Spec.Authorizer")]:
    name = [k for k in MUT if k.startswith(key)][0]
    f, old, new = MUT[name]
    for mutated in (False, True):
        shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
        if mutated:
            s = open(f).read(); assert old in s; open(f, "w").write(s.replace(old, new, 1))
        b = subprocess.run(["lake", "build", target], capture_output=True, text=True)
        r = subprocess.run(["lake", "env", "lean", witness], capture_output=True, text=True)
        first = (r.stdout + r.stderr).strip().split("\n")[0][:160]
        print(f"[{name}] mutated={mutated} spec build rc={b.returncode} witness rc={r.returncode}: {first}")
shutil.rmtree("K8sAuthz"); shutil.copytree("K8sAuthz.orig", "K8sAuthz")
