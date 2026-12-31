//! What a machine that was lost or taken over tries in the group of the Human's machines.

use murmur_proto::*;

use super::{changes::PIN, login::secret, ssh::with_pin};
use crate::common::{raw, thief::Thief, *};

/// Every machine of the room hears the mark of the password. It opens no group.
#[tokio::test(flavor = "multi_thread")]
async fn the_mark_of_the_password_brings_no_machine_into_the_group() {
    let (mut a, mut b) = with_pin().await;
    let is_one = |status: &Status| status.login.as_ref().unwrap().machines.len() == 2;
    b.until("one group", is_one).await;
    let thief = Thief::takes(&mut a, &b).await;
    let take_in = PeerAsked::Own(PeerOwn::TakeIn {
        proof: raw::mark(&a),
    });
    for typed in [None, Some((Knows::Password, "words of the thief"))] {
        let answer = thief.ask(&take_in, typed).await;
        let PeerAnswer::Failed(failure) = &answer else {
            panic!("{answer:?}");
        };
        assert_eq!(failure.code, "login.other_password");
    }
    b.stop().await;
}
