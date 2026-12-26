//! Home Assistant owns the remote value. A refresh never schedules a write.
//! Only local variable actions and LVGL change callbacks enter local_edit.
use super::*;

pub(super) fn test(code: String) -> Y {
    m(vec![("lambda", Y::Blk(code))])
}

pub(super) fn branch(condition: Y, yes: Vec<Y>, no: Vec<Y>) -> Y {
    let mut body = vec![("condition", condition), ("then", Y::L(yes))];
    if !no.is_empty() {
        body.push(("else", Y::L(no)));
    }
    m(vec![("if", m(body))])
}

fn connected() -> Y {
    m(vec![("api.connected", m(vec![("state_subscription_only", Y::P("true".into()))]))])
}

/// Connected to the API, without requiring a state subscription: button actions work in
/// projects that have no Home Assistant state links at all.
fn api_connected() -> Y {
    m(vec![("api.connected", Y::M(vec![]))])
}

fn run(id: String) -> Y {
    m(vec![("script.execute", Y::P(id))])
}

fn action(action: &str, entity: &str) -> Y {
    m(vec![("homeassistant.action", m(vec![
        ("action", Y::P(action.into())),
        ("data", m(vec![("entity_id", Y::S(entity.into()))])),
    ]))])
}

/// Shows the `offline` page while Home Assistant is not connected and `home` once it is. It polls rather than using
/// `on_client_connected`, which fires before Home Assistant has subscribed (and also for the log viewer).
pub(super) fn offline_screen(offline: &str, home: &str) -> Y {
    let showing = || m(vec![("lvgl.page.is_showing", Y::P(offline.into()))]);
    let show = |page: &str| m(vec![("lvgl.page.show", Y::P(page.into()))]);
    let leave = branch(showing(), vec![show(home)], vec![]);
    let enter = branch(m(vec![("not", showing())]), vec![show(offline)], vec![]);
    m(vec![("interval", Y::P("500ms".into())), ("then", Y::L(vec![branch(connected(), vec![leave], vec![enter])]))])
}

/// A Home Assistant action that only runs while the ESPHome API is connected.
pub(super) fn connected_action(service: &str, entity: &str) -> Y {
    branch(api_connected(), vec![action(service, entity)], vec![])
}

impl Gen<'_> {
    pub(super) fn local_edit(&self, name: &str, code: String) -> Vec<Y> {
        let prefix = &self.prog.prefix;
        let mut actions = vec![act(code)];
        let mut allow = format!("id({prefix}_ready_{name})");
        if self.binds.contains_key(name) {
            let refresh = format!("{prefix}_update_{name}");
            // Some controls notify synchronously when their value is set in code.
            allow.push_str(&format!(" && !id({refresh}).is_running()"));
            actions.push(run(refresh));
        }
        let Some(link) = self.links.get(name) else { return actions };
        if link.write {
            actions.push(run(format!("{prefix}_send_{name}")));
        }
        vec![branch(test(format!("return {allow};")), actions, vec![])]
    }

    pub(super) fn home_assistant(&self, top: &mut Vec<(String, Y)>, globals: &mut Vec<Y>, scripts: &mut Vec<Y>) {
        let prefix = &self.prog.prefix;
        let mut imports = BTreeMap::<&str, Vec<Y>>::new();
        let mut disconnect = vec![];
        for (&name, h) in &self.links {
            let kind = self.var_kind(name);
            let (text, float) = (kind == "string", kind == "float");
            let brightness = !text && h.brightness();
            let binary = !text && !brightness && h.on_off();
            let value = self.global_id(name);
            let ready = format!("{prefix}_ready_{name}");
            let source = format!("{prefix}_source_{name}");
            let send = format!("{prefix}_send_{name}");
            globals.push(m(vec![
                ("id", Y::P(ready.clone())),
                ("type", Y::P("bool".into())),
                ("restore_value", Y::P("no".into())),
                ("initial_value", Y::S("false".into())),
            ]));
            let mut inbound = vec![];
            let mut offline = vec![];
            if h.write {
                let stop = m(vec![("script.stop", Y::P(send.clone()))]);
                inbound.push(stop.clone());
                offline.push(stop);
                let mut on_off = false;
                let call = if brightness {
                    on_off = false;
                    let on = m(vec![("homeassistant.action", m(vec![
                        ("action", Y::P("light.turn_on".into())),
                        ("data", m(vec![
                            ("entity_id", Y::S(h.entity.clone())),
                            ("brightness_pct", Y::Lam(format!("return std::to_string(id({value}));"))),
                        ])),
                    ]))]);
                    let off = action("light.turn_off", &h.entity);
                    branch(test(format!("return id({value}) != 0;")), vec![on], vec![off])
                } else if let Some((on, off)) = h.on_off_actions() {
                    on_off = true;
                    let on = action(on, &h.entity);
                    let off = action(off, &h.entity);
                    branch(test(format!("return id({value}) != 0;")), vec![on], vec![off])
                } else if let Some((action, field)) = h.write_action() {
                    m(vec![("homeassistant.action", m(vec![
                        ("action", Y::P(action.into())),
                        ("data", m(vec![
                            ("entity_id", Y::S(h.entity.clone())),
                            (field, Y::Lam(format!("return std::to_string(id({value}));"))),
                        ])),
                    ]))])
                } else {
                    panic!("validated Home Assistant binding")
                };
                // Never replay a stale edit after a disconnect or a newer incoming value.
                let changed = if brightness {
                    let state_source = format!("{source}_state");
                    test(format!("return id({ready}) && (id({state_source}).state ? (!std::isfinite(id({source}).state) || id({value}) != lroundf(id({source}).state * 100.0f / 255.0f)) : id({value}) != 0);"))
                } else if binary {
                    test(format!("return id({ready}) && id({value}) != (id({source}).state ? 1 : 0);"))
                } else if float {
                    test(format!("return id({ready}) && std::abs(id({value}) - id({source}).state) > 0.0005f;"))
                } else {
                    test(format!("return id({ready}) && id({value}) != lroundf(id({source}).state);"))
                };
                let condition = m(vec![("and", Y::L(vec![connected(), changed]))]);
                // On/off links send straight away. Numeric writes keep a short delay so dragging
                // and repeated +/- presses are coalesced into one action.
                let mut then = Vec::new();
                if !on_off {
                    then.push(m(vec![("delay", Y::P("450ms".into()))]));
                }
                then.push(branch(condition, vec![call], vec![]));
                scripts.push(m(vec![
                    ("id", Y::P(send.clone())),
                    ("mode", Y::P("restart".into())),
                    ("then", Y::L(then)),
                ]));
            }

            let platform = if binary {
                "binary_sensor"
            } else if text {
                "text_sensor"
            } else {
                "sensor"
            };
            let mut extra_imports: Vec<(&str, Y)> = vec![];
            if brightness {
                let state_source = format!("{source}_state");
                inbound.push(act(format!("if (std::isfinite(x) && x >= 0.0f && x <= 255.0f && id({state_source}).state) {{\n  id({ready}) = true;\n  id({value}) = lroundf(x * 100.0f / 255.0f);\n}}")));
                let mut state_inbound: Vec<Y> = vec![];
                if h.write {
                    state_inbound.push(m(vec![("script.stop", Y::P(send.clone()))]));
                }
                state_inbound.push(act(format!("id({ready}) = true;\nif (!x) {{\n  id({value}) = 0;\n}} else if (std::isfinite(id({source}).state)) {{\n  id({value}) = lroundf(id({source}).state * 100.0f / 255.0f);\n}}")));
                offline.push(act(format!("id({ready}) = false;")));
                if self.binds.contains_key(name) {
                    let refresh = run(format!("{prefix}_update_{name}"));
                    inbound.push(refresh.clone());
                    state_inbound.push(refresh.clone());
                    offline.push(refresh);
                }
                disconnect.extend(offline);
                let config = vec![
                    ("platform", Y::P("homeassistant".into())),
                    ("id", Y::P(source.clone())),
                    ("internal", Y::P("true".into())),
                    ("entity_id", Y::S(h.entity.clone())),
                    ("attribute", Y::S(h.attribute.clone())),
                    ("on_value", Y::L(inbound)),
                ];
                imports.entry(platform).or_default().push(m(config));
                let state_config = vec![
                    ("platform", Y::P("homeassistant".into())),
                    ("id", Y::P(state_source)),
                    ("internal", Y::P("true".into())),
                    ("entity_id", Y::S(h.entity.clone())),
                    ("trigger_on_initial_state", Y::P("true".into())),
                    ("on_state", m(vec![("then", Y::L(state_inbound))])),
                ];
                extra_imports.push(("binary_sensor", m(state_config)));
                for (k, v) in extra_imports {
                    imports.entry(k).or_default().push(v);
                }
                continue;
            } else if binary {
                inbound.push(act(format!("id({ready}) = true;\nid({value}) = x ? 1 : 0;")));
            } else {
                let (valid, converted) = if text {
                    (r#"!x.empty() && x != "unknown" && x != "unavailable" && x != "None""#, "x")
                } else if float {
                    ("std::isfinite(x)", "std::round(x * 1000.0f) / 1000.0f")
                } else {
                    ("std::isfinite(x) && x >= -2147483648.0f && x < 2147483648.0f", "lroundf(x)")
                };
                inbound.push(act(format!("id({ready}) = {valid};\nif (id({ready})) id({value}) = {converted};")));
            }
            offline.push(act(format!("id({ready}) = false;")));
            if self.binds.contains_key(name) {
                let refresh = run(format!("{prefix}_update_{name}"));
                inbound.push(refresh.clone());
                offline.push(refresh);
            }
            disconnect.extend(offline);
            let mut config = vec![
                ("platform", Y::P("homeassistant".into())),
                ("id", Y::P(source)),
                ("internal", Y::P("true".into())),
                ("entity_id", Y::S(h.entity.clone())),
            ];
            if !h.attribute.is_empty() {
                config.push(("attribute", Y::S(h.attribute.clone())));
            }
            if binary {
                // Fire on_state when HA sends the current state on boot/connect so the
                // panel shows it even when the value is the same as the default.
                config.push(("trigger_on_initial_state", Y::P("true".into())));
                config.push(("on_state", m(vec![("then", Y::L(inbound))])));
            } else {
                config.push(("on_value", Y::L(inbound)));
            }
            imports.entry(platform).or_default().push(m(config));
        }
        for (key, sensors) in imports {
            top.push((key.into(), Y::L(sensors)));
        }
        // Disconnecting the log viewer should not mark a connected panel offline.
        let mut api = vec![];
        if !self.links.is_empty() {
            let offline = branch(m(vec![("not", connected())]), disconnect, vec![]);
            api.push(("on_client_disconnected".into(), Y::L(vec![offline])));
        }
        top.push(("api".into(), m(api)));
    }
}
