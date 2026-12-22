import subprocess, sys
L="crates/ardia-state/src/persistence/session/leftovers.rs"
T="crates/ardia-state/src/store.rs"
mutants=[
 ("1 nothing is cleaned up",T,"            session::leftovers::clean_up_in_background(dir);","            drop(dir);"),
 ("2 cut-short leftovers stay",L,".is_err_and(|problem| problem.is_eof())",".is_err_and(|problem| problem.is_eof() && written.len() > 1 << 20)"),
 ("3 whole leftovers go",L,"&& fs::read(&path).is_ok_and(|bytes| is_cut_short(&bytes))","&& fs::read(&path).is_ok_and(|bytes| is_cut_short(&bytes) || !bytes.is_empty())"),
 ("4 unreadable leftovers go",L,"&& fs::read(&path).is_ok_and(|bytes| is_cut_short(&bytes))","&& fs::read(&path).map_or(true, |bytes| is_cut_short(&bytes))"),
 ("5 a live process's leftovers go",L,"is_some_and(|pid| !platform::may_be_running(pid))","is_some()"),
 ("6 fresh leftovers go",L,"age.is_some_and(|age| age >= ABANDONED_AFTER)","(age.is_none() || age >= Some(Duration::ZERO))"),
 ("7 links are followed",L,"fs::symlink_metadata(path)","fs::metadata(path)"),
 ("8 loose names match",L,"(exact && is_saved_document(document))","(exact || is_saved_document(document))"),
]
def test(name,*what):
    r=subprocess.run(["cargo","test","-p","ardia-state","--lib","--",*what,"--nocapture"],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,encoding="utf-8",errors="replace")
    keep=[l for l in r.stdout.splitlines() if l.startswith(("error","  -->","   -->")) or "test result" in l or l.endswith("FAILED") or "crash folders" in l or "panicked" in l]
    print("=====",name,"exit",r.returncode); print("\n".join(l[:230] for l in keep[:40]),flush=True); return r.returncode, "test result" in r.stdout
bad,_=test("baseline","leftovers","crash_tests","temp_name")
for name,p,a,b in mutants:
    text=open(p,encoding="utf-8",newline="").read(); crlf="\r\n" in text
    assert text.count(a)==1,name
    open(p,"w",encoding="utf-8",newline="").write(text.replace(a,b))
    code,ran=test("MUTANT "+name,"leftovers")
    print("MUTANT",name,"DID NOT BUILD" if not ran else "caught" if code else "MISSED",flush=True)
    open(p,"w",encoding="utf-8",newline="").write(text)
whole,_=test("whole library")
sys.exit(bad|whole)
