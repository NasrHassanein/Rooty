//! T037: what a launch does before any window opens.

use std::ffi::OsString;

use rooty_app::launch::Launch;
use rooty_app::single_instance::{Request, Source};
use rooty_app::startup::{ASKPASS_TOKEN_VAR, Mode, mode, user_name};

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |k| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| OsString::from(v))
    }
}

#[test]
fn askpass_launch_never_starts_the_app() {
    let args = vec!["Password for web1:".to_owned()];
    assert_eq!(
        mode(env(&[(ASKPASS_TOKEN_VAR, "ab12")]), &args),
        Mode::Askpass
    );
    // An empty token is not an askpass launch.
    assert_eq!(
        mode(env(&[(ASKPASS_TOKEN_VAR, "")]), &[]),
        Mode::App(Launch {
            request: Request::activate(Source::None, vec![]),
            rejected_link: None
        })
    );
}

#[test]
fn host_arguments_become_the_launch_request() {
    let args = vec!["--verbose".to_owned(), "web1".to_owned(), "db1".to_owned()];
    assert_eq!(
        mode(env(&[]), &args),
        Mode::App(Launch {
            request: Request::activate(Source::Cli, vec!["web1".into(), "db1".into()]),
            rejected_link: None
        })
    );
    assert_eq!(
        mode(env(&[]), &[]),
        Mode::App(Launch {
            request: Request::activate(Source::None, vec![]),
            rejected_link: None
        })
    );
}

#[test]
fn user_name_comes_from_the_environment() {
    assert_eq!(user_name(env(&[("USER", "ana")])), "ana");
    assert_eq!(user_name(env(&[("USERNAME", "bo")])), "bo");
    assert_eq!(user_name(env(&[("USER", "")])), "user");
}
