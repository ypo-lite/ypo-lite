# Keys and layers: a group owns what it controls

How `<controls>` is organised in `y-coustic`, and what it asks of
`y-coustic-config`. It supersedes the table in *Controls* of
[`y-coustic.md`](y-coustic.md).

## The problem

Today `<controls>` is a product: every `<keys>` group is crossed with **every**
`<layer>`.

```xml
<controls>
  <keys up="VolumeUp"   down="VolumeDown" mute="VolumeMute"/>
  <keys up="Win+NumAdd" down="Win+NumSub" mute="Win+Numpad0"/>

  <layer mod="none"  target="master"/>
  <layer mod="Shift" target="mic"/>
  <layer mod="Ctrl"  target="focused"/>
</controls>
```

That is right for the keyboard's own volume keys: one set of keys, and the
modifier you hold says what they control. It is wrong as soon as there are
several sets of keys, because the layers are shared:

* A set of keys that **only** handles the microphone (a `Win+Alt+M` mute, an up
  and a down of its own) cannot exist: it would also get the master, the
  focused-application and the pointed layers, on the same keys with other
  modifiers.
* The same for a set that only drives the **focused application**.
* Two sets of keys cannot have different layers (the numpad wanting `Alt`
  where the media keys want `Ctrl`).

The single `<hotkey>`s can do one-off things (`target="mic"`), but only one key
for one action each; a pair of up and down keys for the microphone is two
entries, and there is no layer on them at all. And layers are of little use
there: a one-off key already says what it controls.

## The model

**A `<keys>` group owns how its keys are aimed, and there is nothing shared.**
One of two, written on the group itself:

| Scope | Written | Meaning |
| --- | --- | --- |
| **A target** | `target="mic"` | the keys control that target, with no modifier held. The shorthand for a set of keys that does one thing |
| **Layers** | `<layer>` children of the `<keys>` | the group is crossed with its own layers: the modifier held says what the keys control |

```xml
<controls>
  <!-- the keyboard's volume keys: the modifier says what they control -->
  <keys up="VolumeUp" down="VolumeDown" mute="VolumeMute" plain="windows">
    <layer mod="none"  target="master"/>
    <layer mod="Shift" target="mic"/>
    <layer mod="Ctrl"  target="focused"/>
  </keys>

  <!-- a mute of the microphone, and nothing else -->
  <keys mute="Win+Alt+M" target="mic"/>

  <!-- the focused application, on keys of their own -->
  <keys up="Win+Alt+PageUp" down="Win+Alt+PageDown" target="focused"/>
</controls>
```

**What stays.** `up`, `down`, `mute` (at least one) and `plain` on a group. The
rules of `expand`: `plain="windows"` leaves the bare media keys to Windows, a
media key is hook-only, a combination used twice keeps the first use and warns,
an `Alt` layer warns. `<hotkeys>` stays as it is, for what a group cannot say
(`set-volume`, `mixer`) and for one-off keys; it has no layers.

**Reading.**

* `target` and `<layer>` children on one group: the layers win and the target is
  warned about as ignored.
* A group with neither controls nothing: a warning, and it is kept in the file.
* An unknown `target` is a warning, and the group controls nothing until fixed.
* A `<layer>` directly under `<controls>`, as the files written so far have, is
  no longer read: it is warned about ("a `<layer>` belongs inside a `<keys>`")
  and kept in the file as a comment holding its own XML, as every element the
  reader cannot use already is. Nothing is released, so there is no
  compatibility mode; the shipped default is rewritten, and a hand-written file
  needs its layers moved into its groups (the warning says so).

**The warnings** name the group ("the keys VolumeUp / VolumeDown / VolumeMute")
so a collision can be found when there are several groups.

## Decisions

1. **No shared layers.** A shared default would make the XML shorter and the
   editor worse: a group's card would depend on a section elsewhere, editing
   that section would silently change several groups, and there would be a third
   state to explain. Repeating layers is what the editor is for: *Duplicate
   group* copies a group with its layers, and *Copy layers from…* copies them
   from another group onto this one.
2. **`target` on a group is the shorthand for the common case**, a set of keys
   that controls one thing. It is a layer with no modifier, so it turns into
   own layers without changing what it does.
3. **`<hotkeys>` stays and gets no layers.** A group with a `target` covers up,
   down and mute for anything; `<hotkey>` remains for `set-volume` and `mixer`,
   and for the key someone wants to read in one line. The docs say which to
   prefer.
4. **No new action on a group.** A group is up, down, mute: what a layer makes
   sense for. Anything else is a `<hotkey>`.
5. **The Keys screen has a card per group**: its three keys, then *Controls* as
   two choices (*One target*, *Layers by modifier*), then the target combo or
   the layers table. No section outside the groups.
## As built

- `controls.rs`: `KeysGroup { …, scope: Scope }` with `Scope::Target(Target)` or
  `Scope::Layers(Vec<Layer>)`; `Controls` has only `keys`. `controls::expand` crosses
  each group with the layers its scope gives, and warns (naming the group) on `Alt`,
  duplicates, and a group that controls nothing. The reader gives `<keys>` a `target`
  and `<layer>` children; a top-level `<layer>` is warned about and kept as a comment.
  Unlike a purely additive change this breaks files with top-level layers: the user's
  own `y-coustic.xml` needs its layers moved into their groups.
- Round trip (`kept`, `to_xml`, `edit.rs`): `kept::GroupPart { part, layers, tail }` per
  group so a group's layers keep their comments; a group with layers is written with
  children, with a target as an attribute. `insert/remove/move_group_layer`,
  `set_group_scope`, `copy_group_layers`; groups move, remove and duplicate with their
  layers' parts.
- `y-coustic-config`: `GroupScope`, `GroupTarget`, `GroupLayerModifier/Target`,
  `AddGroupLayer`, `MoveGroupLayer`, `RemoveGroupLayer`, `DuplicateGroup`, `CopyLayers`.
  Switching to a target keeps the first layer's target (with Undo when it drops layers);
  switching to layers makes the target the one bare layer. `keys_view::group_card`: keys
  in an `AutoGrid`, *Controls* as two choices, the target combo or `layers_block`
  (*Copy the layers of group N* are buttons, because a combo would keep showing its last
  choice). The readout does not name a binding's group (`expand` returns bindings only)
  and the Alt warning stays in the readout.
- The shipped `rsc/y-coustic.xml` writes the media group's four layers and the numpad
  group's four; `docs/examples/y-coustic.xml` shows a target.
