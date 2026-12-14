//! What the screens are built of over the toolkit's controls: the same controls
//! bound to an [`Edit`].

use windows_reactor::*;
use ypo_ui::prelude::*;

use crate::edit::Edit;
use crate::{ConfigApp, Msg};

/// A float a control reports, as a whole number.
pub fn whole(value: f64) -> u32 {
    value.round().max(0.0) as u32
}

pub fn position<T: PartialEq>(options: &[(T, &'static str)], value: T) -> Option<usize> {
    options.iter().position(|(option, _)| *option == value)
}

/// A combo box over `options`.
pub fn choose<T: Clone + PartialEq + 'static>(
    context: &ViewContext<ConfigApp>,
    options: &'static [(T, &'static str)],
    current: T,
    make: fn(T) -> Edit,
) -> View {
    let chosen = context.callback(move |index: Option<usize>| {
        match index.and_then(|index| options.get(index)) {
            Some((value, _)) => Msg::Edit(make(value.clone())),
            None => Msg::Ignored,
        }
    });
    let labels = options.iter().map(|(_, label)| *label);
    combo(labels, position(options, current), chosen).into()
}

/// A short row of choices over `options`.
pub fn row<T: Clone + PartialEq + 'static>(
    context: &ViewContext<ConfigApp>,
    options: &'static [(T, &'static str)],
    current: T,
    make: fn(T) -> Edit,
) -> View {
    let choices: Vec<Choice<'_>> = options
        .iter()
        .map(|(_, label)| Choice::new(label))
        .collect();
    segmented(
        &choices,
        position(options, current),
        context.callback(move |index: usize| match options.get(index) {
            Some((value, _)) => Msg::Edit(make(value.clone())),
            None => Msg::Ignored,
        }),
    )
}

pub fn toggle(context: &ViewContext<ConfigApp>, on: bool, make: fn(bool) -> Edit) -> View {
    switch(on, context.callback(move |on: bool| Msg::Edit(make(on))))
}

/// A slider and a box over a whole number.
pub fn range(
    context: &ViewContext<ConfigApp>,
    value: usize,
    (low, high): (usize, usize),
    make: fn(u32) -> Edit,
) -> View {
    let edit = move |value: f64| Msg::Edit(make(whole(value)));
    range_input(
        value as f64,
        low as f64,
        high as f64,
        1.0,
        context.callback(edit),
        context.callback(move |value: Option<f64>| value.map_or(Msg::Ignored, edit)),
    )
}

/// A slider and a box over a number with two decimals.
pub fn decimal(
    context: &ViewContext<ConfigApp>,
    value: f32,
    (low, high): (f32, f32),
    make: fn(f64) -> Edit,
) -> View {
    range_input(
        crate::edit::shown(value),
        f64::from(low),
        f64::from(high),
        // As fine as what is shown: a coarser step would move a value the file
        // has, and report that as a change.
        0.01,
        context.callback(move |value: f64| Msg::Edit(make(value))),
        context.callback(move |value: Option<f64>| {
            value.map_or(Msg::Ignored, |value| Msg::Edit(make(value)))
        }),
    )
}
