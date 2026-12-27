//! The app's side of `tests/extension/live.mjs`: the real hub, rules and signatures behind a real browser, with a stand-in
//! only for the person. Run by that script and by nothing else.

use super::*;
use crate::hub::Hub;

/// Says yes to every passkey request, with a vault in memory, until there is a file named `stop` in `SCRIGNO_HOME`.
#[test]
#[ignore = "run by tests/extension/live.mjs"]
fn serve_a_browser() {
    let home = std::path::PathBuf::from(std::env::var_os("SCRIGNO_HOME").expect("never on the person's own data"));
    let hub: Hub<Browser> = Hub::default();
    hub.start_at(crate::browser::endpoint());
    hub.set_unlocked(true);
    let mut session = Session::ephemeral(VaultData::new("live"));
    let mut rules = Passkeys::default();
    println!("listening");
    let end = std::time::Instant::now() + Duration::from_secs(120);
    while !home.join("stop").exists() && std::time::Instant::now() < end {
        for mut request in hub.take_incoming() {
            // the peer is the real `scrigno`, but this process is not: it is the test binary
            request.peer.is_scrigno = true;
            rules.intake(vec![request], &session.data);
            let Some(prompt) = rules.front() else { continue };
            let id = prompt.accounts[0].id.clone();
            let verified = prompt.ceremony.verify == Verify::Required;
            println!("{:?}", rules.decide(Choice::Allow { id, verified }, &mut session).lines);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    hub.stop();
}
