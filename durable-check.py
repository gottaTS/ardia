import subprocess, sys, re
B="crates/ardia-state/src/"
def cargo(*what):
    r=subprocess.run(["cargo","test","-p","ardia-state","--lib","--",*what,"--nocapture"],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,encoding="utf-8",errors="replace")
    return r.returncode,r.stdout.splitlines()
def show(name,r):
    code,out=r
    keep=[l for l in out if l.startswith(("error","   -->","  -->","BENCH")) or "test result" in l or l.endswith("FAILED") or "crash folders" in l or "panicked" in l or re.match(r"^\d+ of \d+: ",l) or "finished true" in l]
    print("=====",name,"exit",code); print("\n".join(l[:260] for l in keep[:45]),flush=True); return code
def swap(p,a,b):
    t=open(p,encoding="utf-8",newline="").read()
    if "\r\n" in t: a,b=a.replace("\n","\r\n"),b.replace("\n","\r\n")
    assert t.count(a)==1,(p,a,t.count(a)); open(p,"w",encoding="utf-8",newline="").write(t.replace(a,b)); return t
bad=show("whole library",cargo())
for name,p,a,b in [
 ("1 Windows doesn't flush the rename",B+"persistence/settle_file.rs","super::sync_file(file, to)","{\n        let _ = (file, to);\n        Ok(())\n    }"),
 ("2 the folder isn't synced",B+"persistence/settle_folder.rs","super::sync_dir(root)","{\n        let _ = root;\n        Ok(())\n    }"),
]:
    t=swap(p,a,b); code=show("MUTANT "+name,cargo("crash_tests")); print("MUTANT",name,"caught" if code else "MISSED",flush=True); open(p,"w",encoding="utf-8",newline="").write(t)
if "--bench" in sys.argv:
    swap(B+"persistence/settle_file.rs","pub(super) fn settle(","pub(super) static SKIPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);\n\npub(super) fn settle(")
    swap(B+"persistence/settle_file.rs","    super::sync_file(file, to)","    if SKIPPED.load(std::sync::atomic::Ordering::Relaxed) {\n        return Ok(());\n    }\n    super::sync_file(file, to)")
    swap(B+"persistence/mod.rs","    #[test]\n    fn writes_are_atomic_and","""    #[test]
    fn bench_save_time() {
        for (label, size, rounds) in [("small 20 KB", 20_000, 400), ("large 5 MB", 5_000_000, 80), ("largest 60 MB", 60_000_000, 8)] {
            let dir = tempfile::tempdir().unwrap();
            let data = DataDir::new(dir.path());
            let mut times = [Vec::new(), Vec::new()];
            for round in 0..rounds {
                for turn in 0..2 {
                    let before = (round + turn) % 2 == 0;
                    let bytes = vec![b'a' + (round % 20) as u8; size];
                    settle_file::SKIPPED.store(before, Ordering::Relaxed);
                    let started = std::time::Instant::now();
                    data.write_atomic("session.json", &bytes).unwrap();
                    times[usize::from(!before)].push(started.elapsed().as_secs_f64() * 1000.0);
                }
            }
            for (which, times) in ["before", "after"].iter().zip(&mut times) {
                times.sort_by(f64::total_cmp);
                let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize];
                println!("BENCH {label} {which}: median {:.2} ms, 95% {:.2} ms, slowest {:.2} ms, n {}", at(0.5), at(0.95), at(1.0), times.len());
            }
        }
    }

    #[test]
    fn writes_are_atomic_and""")
    for run in range(2): show("bench %d"%(run+1),cargo("bench_save_time"))
sys.exit(bad)
