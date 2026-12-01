//! Isolated protocol fixture compiled by the host regression tests; never installed.
use std::io::{self,BufRead,Write};
fn main(){
    let mode=std::env::args().nth(1).unwrap_or_default();
    for line in io::stdin().lock().lines(){
        if line.is_err(){break;}
        match mode.as_str(){
            "die"=>std::process::exit(2),
            "malformed"=>println!("not JSON"),
            "oversized"=>println!("{}","x".repeat(1024*1024+1)),
            "timeout"=>std::thread::sleep(std::time::Duration::from_secs(30)),
            "unauthorized"=>println!(r#"{{"request_id":1,"tree":{{"kind":"label","id":"root","text":"ok"}},"calls":[{{"method":"player_pause"}}]}}"#),
            _=>println!(r#"{{"request_id":1,"tree":{{"kind":"label","id":"root","text":"ok"}},"state":{{"retained":true}}}}"#),
        }
        let _=io::stdout().flush();
    }
}
