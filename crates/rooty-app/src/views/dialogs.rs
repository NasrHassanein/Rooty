//! Modal questions of the session flow (FR-017, FR-017b, FR-017e, FR-017f): a generic
//! choice dialog (close/quit confirmation, clipboard write, paste warning, save offer) and
//! the secret prompt with a masked field.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Entity, Focusable as _, ParentElement as _, SharedString, Styled as _,
    Window, div,
};
use gpui_component::WindowExt as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};

use crate::i18n::I18n;
use crate::secret_prompt::SecretRequest;

/// What a button does; the dialog closes afterwards.
pub type OnChoice = Rc<dyn Fn(&mut Window, &mut App)>;

/// One button.
pub struct Choice {
    /// Button text.
    pub label: SharedString,
    /// The default (highlighted) button.
    pub primary: bool,
    /// Its action.
    pub on: OnChoice,
}

impl Choice {
    /// A button.
    pub fn new(
        label: impl Into<SharedString>,
        primary: bool,
        on: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            primary,
            on: Rc::new(on),
        }
    }

    /// A button that only closes the dialog.
    pub fn close(label: impl Into<SharedString>) -> Self {
        Self::new(label, false, |_, _| {})
    }
}

/// Builds an extra control for the dialog body, such as a checkbox.
pub type Extra = Rc<dyn Fn() -> gpui::AnyElement>;

/// Shows `title`, `body` lines (`mono` lines in a monospace box, for previews) and buttons.
pub fn choices(
    window: &mut Window,
    cx: &mut App,
    title: SharedString,
    body: Vec<SharedString>,
    mono: Option<SharedString>,
    buttons: Vec<Choice>,
) {
    choices_with(window, cx, title, body, mono, None, buttons);
}

/// [`choices`] with a control below the text.
pub fn choices_with(
    window: &mut Window,
    cx: &mut App,
    title: SharedString,
    body: Vec<SharedString>,
    mono: Option<SharedString>,
    extra: Option<Extra>,
    buttons: Vec<Choice>,
) {
    let buttons: Rc<Vec<Choice>> = Rc::new(buttons);
    window.open_dialog(cx, move |dialog, _, _| {
        let mut content = div().flex().flex_col().gap_2();
        for line in &body {
            content = content.child(line.clone());
        }
        if let Some(text) = &mono {
            content = content.child(
                div()
                    .font_family("monospace")
                    .text_sm()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .max_h_48()
                    .overflow_hidden()
                    .child(text.clone()),
            );
        }
        if let Some(extra) = &extra {
            content = content.child(extra());
        }
        let mut footer = div().flex().justify_end().gap_2();
        for (i, choice) in buttons.iter().enumerate() {
            let on = Rc::clone(&choice.on);
            let mut b = Button::new(("dialog-choice", i)).label(choice.label.clone());
            if choice.primary {
                b = b.primary();
            }
            footer = footer.child(b.on_click(move |_, window, cx| {
                on(window, cx);
                window.close_dialog(cx);
            }));
        }
        dialog.title(title.clone()).child(content).footer(footer)
    });
}

/// Asks for a password or passphrase. OK answers the request; closing the dialog any other
/// way drops it, which tells `ssh` there is no secret.
pub fn secret(window: &mut Window, cx: &mut App, i18n: &I18n, request: SecretRequest) {
    let title = match &request.account {
        rooty_ssh::keyring::Account::Password { host } => {
            i18n.tr_text("secret-prompt-password", &[("host", host.clone())])
        }
        rooty_ssh::keyring::Account::Passphrase { host, key_file } => i18n.tr_text(
            "secret-prompt-passphrase",
            &[("host", host.clone()), ("key", key_file.clone())],
        ),
    };
    let prompt_text = SharedString::from(request.prompt.trim().to_owned());
    let ok = SharedString::from(i18n.tr("secret-prompt-ok", &[]));
    let cancel = SharedString::from(i18n.tr("dialog-cancel", &[]));
    let input: Entity<InputState> = cx.new(|cx| InputState::new(window, cx).masked(true));
    let pending = Rc::new(RefCell::new(Some(request)));
    let submit = {
        let (input, pending) = (input.clone(), Rc::clone(&pending));
        Rc::new(move |cx: &mut App| {
            let value = input.read(cx).value().to_string();
            if let Some(r) = pending.borrow_mut().take() {
                r.answer(Some(rooty_ssh::keyring::Secret::new(value)));
            }
        })
    };
    let focus = input.read(cx).focus_handle(cx);
    window.open_dialog(cx, move |dialog, _, _| {
        let (on_ok, on_button) = (Rc::clone(&submit), Rc::clone(&submit));
        let held = Rc::clone(&pending); // dropped with the dialog: unanswered means "no secret"
        dialog
            .title(SharedString::from(title.clone()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(prompt_text.clone())
                    .child(Input::new(&input)),
            )
            .on_ok(move |_, _, cx| {
                on_ok(cx);
                true
            })
            .on_cancel(move |_, _, _| {
                held.borrow_mut().take();
                true
            })
            .footer(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("secret-cancel")
                            .label(cancel.clone())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("secret-ok")
                            .primary()
                            .label(ok.clone())
                            .on_click(move |_, window, cx| {
                                on_button(cx);
                                window.close_dialog(cx);
                            }),
                    ),
            )
    });
    window.focus(&focus, cx);
}
