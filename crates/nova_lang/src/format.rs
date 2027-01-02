//! Canonical deterministic `.nova` pretty-printer.
//!
//! Guarantees that `parse_nova(&format_nova(&file))` round-trips cleanly to an
//! equivalent AST (ignoring source spans).

use std::fmt::Write as _;

use crate::ast::*;

/// Formats a complete [`NovaFile`] into canonical `.nova` source text.
pub fn format_nova(file: &NovaFile) -> String {
    let mut out = String::new();
    if let Some(header) = &file.mod_header {
        let _ = writeln!(out, "mod {}", quote_str(&header.name));
        if !file.decls.is_empty() {
            out.push('\n');
        }
    }
    for (idx, decl) in file.decls.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        write_decl(&mut out, decl);
    }
    out
}

/// Formats a single top-level [`Decl`] into canonical `.nova` source text.
pub fn format_decl(decl: &Decl) -> String {
    let mut out = String::new();
    write_decl(&mut out, decl);
    out
}

/// Formats an arithmetic/comparison [`Expr`] into canonical `.nova` syntax.
pub fn format_expr(expr: &Expr) -> String {
    let mut out = String::new();
    write_expr(&mut out, expr, 0);
    out
}

/// Format a named record document such as `bundle { ... }`.
pub fn format_record_document(keyword: &str, fields: Vec<(String, CallArgValue)>) -> String {
    let mut out = format!("{keyword} ");
    write_call_arg_value_block(&mut out, &CallArgValue::Record(fields), 0);
    out.push('\n');
    out
}

fn quote_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.is_finite() && v.abs() < 1e15 {
        let i = v as i64;
        if (i as f64) == v {
            return i.to_string();
        }
    }
    format!("{v}")
}

fn fmt_duration(secs: f64) -> String {
    format!("{}s", fmt_num(secs))
}

fn fmt_vec3(v: [f64; 3]) -> String {
    format!("({}, {}, {})", fmt_num(v[0]), fmt_num(v[1]), fmt_num(v[2]))
}

fn fmt_int_range(r: IntRange) -> String {
    if r.min == r.max {
        r.min.to_string()
    } else {
        format!("{}..{}", r.min, r.max)
    }
}

fn fmt_float_range(r: FloatRange) -> String {
    format!("{}..{}", fmt_num(r.min), fmt_num(r.max))
}

fn fmt_surface_finish(f: &SurfaceFinish) -> String {
    format!(
        "({}, {}, {})",
        quote_str(&f.color),
        fmt_num(f.roughness),
        fmt_num(f.metallic)
    )
}

fn bin_prec(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            1
        }
        BinaryOp::Add | BinaryOp::Sub => 2,
        BinaryOp::Mul | BinaryOp::Div => 3,
        BinaryOp::Pow => 4,
    }
}

fn bin_sym(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Pow => "^",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
    }
}

fn write_expr(out: &mut String, expr: &Expr, parent_prec: u8) {
    match expr {
        Expr::Number(n) => out.push_str(&fmt_num(*n)),
        Expr::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Expr::Str(s) => out.push_str(&quote_str(s)),
        Expr::Var(name) => out.push_str(name),
        Expr::Neg(inner) => {
            let need_parens = parent_prec > 4;
            if need_parens {
                out.push('(');
            }
            out.push('-');
            write_expr(out, inner, 5);
            if need_parens {
                out.push(')');
            }
        }
        Expr::Binary { lhs, op, rhs } => {
            let prec = bin_prec(*op);
            let need_parens = prec < parent_prec;
            if need_parens {
                out.push('(');
            }
            let lhs_prec = if matches!(op, BinaryOp::Pow) {
                prec + 1
            } else {
                prec
            };
            let rhs_prec = if matches!(op, BinaryOp::Pow) {
                prec
            } else {
                prec + 1
            };
            write_expr(out, lhs, lhs_prec);
            out.push(' ');
            out.push_str(bin_sym(*op));
            out.push(' ');
            write_expr(out, rhs, rhs_prec);
            if need_parens {
                out.push(')');
            }
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_expr(out, arg, 0);
            }
            out.push(')');
        }
    }
}

fn write_call_arg_value(out: &mut String, value: &CallArgValue) {
    match value {
        CallArgValue::SlashId(id) => out.push_str(id.as_str()),
        CallArgValue::Ident(ident) => out.push_str(ident),
        CallArgValue::Str(s) => out.push_str(&quote_str(s)),
        CallArgValue::Int(i) => {
            let _ = write!(out, "{i}");
        }
        CallArgValue::Float(f) => out.push_str(&fmt_num(*f)),
        CallArgValue::DurationSecs(d) => out.push_str(&fmt_duration(*d)),
        CallArgValue::Percent(p) => {
            let _ = write!(out, "{}%", fmt_num(*p));
        }
        CallArgValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        CallArgValue::Vec3(v) => out.push_str(&fmt_vec3(*v)),
        CallArgValue::Tuple(items) => {
            out.push('(');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_call_arg_value(out, item);
            }
            out.push(')');
        }
        CallArgValue::List(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_call_arg_value(out, item);
            }
            out.push(']');
        }
        CallArgValue::Record(fields) => {
            out.push('{');
            for (idx, (key, value)) in fields.iter().enumerate() {
                out.push_str(if idx > 0 { ", " } else { " " });
                write_record_key(out, key);
                out.push_str(" = ");
                write_call_arg_value(out, value);
            }
            out.push_str(if fields.is_empty() { "}" } else { " }" });
        }
        CallArgValue::Call(call) => write_call_expr(out, call),
        CallArgValue::Expr(expr) => write_expr(out, expr, 0),
    }
}

fn write_record_key(out: &mut String, key: &str) {
    let bare = key
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(key, "true" | "false");
    if bare {
        out.push_str(key);
    } else {
        out.push_str(&quote_str(key));
    }
}

/// The widest line a value stays on before [`write_call_arg_value_block`]
/// breaks it over lines.
const LINE_WIDTH: usize = 96;

/// Write `value` on one line when it fits [`LINE_WIDTH`] from `indent`, and
/// otherwise one record field, list item or call argument a line, each
/// broken the same way.
fn write_call_arg_value_block(out: &mut String, value: &CallArgValue, indent: usize) {
    let mut line = String::new();
    write_call_arg_value(&mut line, value);
    if indent + line.len() <= LINE_WIDTH {
        out.push_str(&line);
        return;
    }
    let pad = " ".repeat(indent + 2);
    match value {
        CallArgValue::Record(fields) => {
            out.push_str("{\n");
            for (key, value) in fields {
                out.push_str(&pad);
                write_record_key(out, key);
                out.push_str(" = ");
                write_call_arg_value_block(out, value, indent + 2);
                out.push_str(",\n");
            }
            out.push_str(&" ".repeat(indent));
            out.push('}');
        }
        CallArgValue::List(items) => {
            out.push_str("[\n");
            for item in items {
                out.push_str(&pad);
                write_call_arg_value_block(out, item, indent + 2);
                out.push_str(",\n");
            }
            out.push_str(&" ".repeat(indent));
            out.push(']');
        }
        CallArgValue::Call(call) => write_call_expr_block(out, call, indent),
        _ => out.push_str(&line),
    }
}

/// Write `call` as [`write_call_arg_value_block`] writes a value.
fn write_call_expr_block(out: &mut String, call: &CallExpr, indent: usize) {
    let mut line = String::new();
    write_call_expr(&mut line, call);
    if indent + line.len() <= LINE_WIDTH {
        out.push_str(&line);
        return;
    }
    let pad = " ".repeat(indent + 2);
    out.push_str(&call.name);
    out.push_str("(\n");
    for arg in &call.args {
        out.push_str(&pad);
        if let Some(name) = &arg.name {
            out.push_str(name);
            out.push_str(" = ");
        }
        write_call_arg_value_block(out, &arg.value, indent + 2);
        out.push_str(",\n");
    }
    out.push_str(&" ".repeat(indent));
    out.push(')');
}

fn write_call_expr(out: &mut String, call: &CallExpr) {
    out.push_str(&call.name);
    out.push('(');
    for (idx, arg) in call.args.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        if let Some(name) = &arg.name {
            out.push_str(name);
            out.push_str(" = ");
        }
        write_call_arg_value(out, &arg.value);
    }
    out.push(')');
}

/// One `name = value` argument per line, each line indented by `indent`.
fn write_kind_args(out: &mut String, name: &str, args: &[(&str, String)], indent: &str) {
    if args.is_empty() {
        let _ = writeln!(out, "{name}()");
        return;
    }
    let _ = writeln!(out, "{name}(");
    for (key, value) in args {
        let _ = writeln!(out, "{indent}  {key} = {value},");
    }
    let _ = writeln!(out, "{indent})");
}

fn fmt_magazine(magazine: &Magazine) -> String {
    match magazine {
        Magazine::Unlimited => "unlimited".to_string(),
        Magazine::Limited { capacity, reload } => {
            let reload = match reload {
                None => "none".to_string(),
                Some(BatchReload { delay_secs, amount }) => format!(
                    "batch(delay = {}, amount = {amount})",
                    fmt_duration(*delay_secs)
                ),
            };
            format!("limited(capacity = {capacity}, reload = {reload})")
        }
    }
}

fn write_section_kind(out: &mut String, kind: &SectionKind) {
    let num = |v: &f64| fmt_num(*v);
    let args: Vec<(&str, String)> = match kind {
        SectionKind::Hull => Vec::new(),
        SectionKind::Thruster { magnitude } => vec![("magnitude", num(magnitude))],
        SectionKind::Controller {
            torque,
            steering_lag_secs,
        } => vec![
            ("torque", num(torque)),
            ("steering_lag", fmt_duration(*steering_lag_secs)),
        ],
        SectionKind::Turret {
            ammo,
            muzzle_speed_mps,
            range_m,
            damage,
            damage_type,
            magazine,
            pivots,
            muzzles,
        } => {
            let pivots = pivots
                .iter()
                .map(|pivot| {
                    let mut call = format!(
                        "pivot(role = {}, speed_deg_s = {}",
                        quote_str(&pivot.role),
                        num(&pivot.speed_deg_s)
                    );
                    if let Some(min) = pivot.min_deg {
                        let _ = write!(call, ", min_deg = {}", num(&min));
                    }
                    if let Some(max) = pivot.max_deg {
                        let _ = write!(call, ", max_deg = {}", num(&max));
                    }
                    call.push(')');
                    call
                })
                .collect::<Vec<_>>()
                .join(", ");
            let muzzles = muzzles
                .iter()
                .map(|muzzle| {
                    format!(
                        "muzzle(id = {}, rpm = {})",
                        quote_str(&muzzle.id),
                        num(&muzzle.rpm)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            vec![
                ("ammo", ammo.to_string()),
                ("muzzle_speed_mps", num(muzzle_speed_mps)),
                ("range_m", num(range_m)),
                ("damage", num(damage)),
                (
                    "damage_type",
                    match damage_type {
                        BulletDamageType::Kinetic => "kinetic",
                        BulletDamageType::Pierce => "pierce",
                    }
                    .to_string(),
                ),
                ("magazine", fmt_magazine(magazine)),
                ("pivots", format!("[{pivots}]")),
                ("muzzles", format!("[{muzzles}]")),
            ]
        }
        SectionKind::Torpedo {
            ammo,
            rpm,
            launch_speed_mps,
            lifetime_secs,
            acceleration_mps2,
            burn_secs,
            arm_secs,
            arm_distance_m,
            ignition_delay_secs,
            nav_constant,
            blast_radius_m,
            blast_damage,
            health,
            weave_angle_deg,
            weave_rate_deg_s,
            magazine,
        } => vec![
            ("ammo", ammo.to_string()),
            ("rpm", num(rpm)),
            ("launch_speed_mps", num(launch_speed_mps)),
            ("lifetime", fmt_duration(*lifetime_secs)),
            ("acceleration_mps2", num(acceleration_mps2)),
            ("burn_time", fmt_duration(*burn_secs)),
            ("arm_time", fmt_duration(*arm_secs)),
            ("arm_distance_m", num(arm_distance_m)),
            ("ignition_delay", fmt_duration(*ignition_delay_secs)),
            ("nav_constant", num(nav_constant)),
            ("blast_radius_m", num(blast_radius_m)),
            ("blast_damage", num(blast_damage)),
            ("health", num(health)),
            ("weave_angle_deg", num(weave_angle_deg)),
            ("weave_rate_deg_s", num(weave_rate_deg_s)),
            ("magazine", fmt_magazine(magazine)),
        ],
        SectionKind::Railgun {
            ammo,
            charge_secs,
            speed_mps,
            range_m,
            damage,
            power,
            rake_radius_m,
            recoil,
            magazine,
        } => {
            let mut args = vec![
                ("ammo", ammo.to_string()),
                ("charge", fmt_duration(*charge_secs)),
                ("speed_mps", num(speed_mps)),
                ("range_m", num(range_m)),
                ("damage", num(damage)),
                ("power", num(power)),
            ];
            if let Some(rake) = rake_radius_m {
                args.push(("rake_radius_m", num(rake)));
            }
            args.push(("recoil", num(recoil)));
            args.push(("magazine", fmt_magazine(magazine)));
            args
        }
        SectionKind::Docking {
            capture_radius_m,
            capture_angle_deg,
            max_speed_mps,
            max_angular_speed_deg_s,
        } => vec![
            ("capture_radius_m", num(capture_radius_m)),
            ("capture_angle_deg", num(capture_angle_deg)),
            ("max_speed_mps", num(max_speed_mps)),
            ("max_angular_speed_deg_s", num(max_angular_speed_deg_s)),
        ],
        SectionKind::CargoIntake {
            reach_m,
            pull_speed_mps,
            capture_gap_m,
            aperture_width_m,
            aperture_height_m,
            eject_speed_mps,
        } => vec![
            ("reach_m", num(reach_m)),
            ("pull_speed_mps", num(pull_speed_mps)),
            ("capture_gap_m", num(capture_gap_m)),
            ("aperture_width_m", num(aperture_width_m)),
            ("aperture_height_m", num(aperture_height_m)),
            ("eject_speed_mps", num(eject_speed_mps)),
        ],
        SectionKind::Mining {
            range_m,
            pulse_interval_secs,
            carve_radius_cells,
        } => vec![
            ("range_m", num(range_m)),
            ("pulse_interval", fmt_duration(*pulse_interval_secs)),
            ("carve_radius_cells", num(carve_radius_cells)),
        ],
    };
    write_kind_args(out, kind.keyword(), &args, "  ");
}

fn write_slash_id_list(out: &mut String, ids: &[SlashId]) {
    out.push('[');
    for (idx, id) in ids.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(id.as_str());
    }
    out.push(']');
}

fn write_cargo_body(out: &mut String, body: &CargoBody, indent: &str) {
    out.push_str("{\n");
    if let Some(cr) = body.credits {
        let _ = writeln!(out, "{indent}  credits = {}", fmt_int_range(cr));
    }
    if body.rolls > 0 {
        let _ = writeln!(out, "{indent}  rolls = {}", body.rolls);
    }
    if !body.items.is_empty() {
        let _ = writeln!(out, "{indent}  items = [");
        for entry in &body.items {
            if let Some(w) = entry.weight {
                let _ = writeln!(
                    out,
                    "{indent}    {{ item = {}, qty = {}, weight = {} }},",
                    entry.item,
                    fmt_int_range(entry.qty),
                    w
                );
            } else {
                let _ = writeln!(
                    out,
                    "{indent}    {{ item = {}, qty = {} }},",
                    entry.item,
                    fmt_int_range(entry.qty)
                );
            }
        }
        let _ = writeln!(out, "{indent}  ]");
    }
    let _ = write!(out, "{indent}}}");
}

fn write_event_handler(out: &mut String, handler: &EventHandler, indent: &str) {
    let _ = write!(out, "{indent}on {}", handler.event);
    if let Some(id) = &handler.once {
        let _ = write!(out, " once {id}");
    }
    if let Some(label) = &handler.label {
        let _ = write!(out, " label {}", quote_str(label));
    }
    if let Some([x, y]) = handler.at {
        let _ = write!(out, " at ({}, {})", fmt_num(x), fmt_num(y));
    }
    out.push_str(" {\n");
    let depth = indent.len() + 2;
    if !handler.filters.is_empty() {
        let _ = write!(out, "{indent}  filter ");
        for (idx, f) in handler.filters.iter().enumerate() {
            if idx > 0 {
                out.push_str(",\n");
                let _ = write!(out, "{indent}         ");
            }
            write_call_expr_block(out, f, depth);
        }
        out.push('\n');
    }
    for action in &handler.actions {
        let _ = write!(out, "{indent}  ");
        write_call_expr_block(out, action, depth);
        out.push('\n');
    }
    let _ = writeln!(out, "{indent}}}");
}

fn write_hull_blueprint(out: &mut String, keyword: &str, bp: &HullBlueprintDecl) {
    let _ = writeln!(out, "{keyword} {} {{", bp.id);
    let _ = writeln!(out, "  name = {}", quote_str(&bp.name));
    if bp.prop {
        out.push_str("  prop = true\n");
    }
    out.push_str("  sections = [\n");
    for s in &bp.sections {
        let _ = write!(
            out,
            "    {{ id = {}, section = {}, pos = {}",
            quote_str(&s.id),
            s.section,
            fmt_vec3(s.pos)
        );
        if s.rot != [0.0, 0.0, 0.0] {
            let _ = write!(out, ", rot = {}", fmt_vec3(s.rot));
        }
        out.push_str(" },\n");
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
}

fn write_decl(out: &mut String, decl: &Decl) {
    match decl {
        Decl::Consts(ConstsDecl::Pricing(c)) => {
            out.push_str("consts pricing {\n");
            let _ = writeln!(
                out,
                "  labor_rate_per_sec = {}",
                fmt_num(c.labor_rate_per_sec)
            );
            let _ = writeln!(out, "  bid_ask_spread = {}", fmt_num(c.bid_ask_spread));
            let _ = writeln!(out, "  scarcity_curve = {}", fmt_num(c.scarcity_curve));
            let _ = writeln!(
                out,
                "  empty_stock_buffer = {}",
                fmt_num(c.empty_stock_buffer)
            );
            let _ = writeln!(
                out,
                "  price_mult_range = {}",
                fmt_float_range(c.price_mult_range)
            );
            out.push_str("}\n");
        }
        Decl::Consts(ConstsDecl::Salvage(c)) => {
            out.push_str("consts salvage {\n");
            let _ = writeln!(
                out,
                "  default_strip_yield = {}",
                fmt_num(c.default_strip_yield)
            );
            out.push_str("}\n");
        }
        Decl::Consts(ConstsDecl::Cargo(c)) => {
            out.push_str("consts cargo {\n");
            let _ = writeln!(out, "  hull_section_cargo_g = {}", c.hull_section_cargo_g);
            let _ = writeln!(out, "  canister_max_mass_g = {}", c.canister_max_mass_g);
            let _ = writeln!(
                out,
                "  credits_adv_scale = {}",
                format_expr(&c.credits_adv_scale)
            );
            let _ = writeln!(
                out,
                "  item_qty_adv_scale = {}",
                format_expr(&c.item_qty_adv_scale)
            );
            out.push_str("}\n");
        }
        Decl::Consts(ConstsDecl::Refurbishment(c)) => {
            out.push_str("consts refurbishment {\n");
            let _ = writeln!(out, "  ship_min_units = {}", c.ship_min_units);
            let basket: Vec<String> = c.ship_basket.iter().map(ToString::to_string).collect();
            let _ = writeln!(out, "  ship_basket = [{}]", basket.join(", "));
            let _ = writeln!(out, "  station_part = {}", c.station_part);
            out.push_str("}\n");
        }
        Decl::HullRepair(hr) => {
            let _ = writeln!(out, "hull_repair {} {{", hr.target);
            let _ = writeln!(out, "  item = {}", hr.item);
            let _ = writeln!(out, "  health = {}", fmt_num(hr.health));
            let _ = writeln!(out, "  duration = {}", fmt_duration(hr.duration_secs));
            out.push_str("}\n");
        }
        Decl::Item(item) => {
            let _ = writeln!(out, "item {} {{", item.id);
            let _ = writeln!(out, "  name = {}", quote_str(&item.name));
            let _ = writeln!(out, "  description = {}", quote_str(&item.description));
            let _ = writeln!(out, "  category = {}", item.category.keyword());
            let _ = writeln!(out, "  mass_g = {}", item.mass_g);
            if let Some(price) = item.target_price_cr {
                let _ = writeln!(out, "  target_price_cr = {price}");
            }
            out.push_str("}\n");
        }
        Decl::Section(sec) => {
            let _ = writeln!(out, "section {} {{", sec.id);
            let _ = writeln!(out, "  name = {}", quote_str(&sec.name));
            let _ = writeln!(out, "  description = {}", quote_str(&sec.description));
            let _ = writeln!(out, "  integrity = {}", fmt_num(sec.health));
            let _ = writeln!(out, "  density = {}", fmt_num(sec.density));
            match &sec.collider {
                ColliderShape::Cuboid(v) => {
                    let _ = writeln!(
                        out,
                        "  collider = cuboid({}, {}, {})",
                        fmt_num(v[0]),
                        fmt_num(v[1]),
                        fmt_num(v[2])
                    );
                }
                ColliderShape::Sphere(r) => {
                    let _ = writeln!(out, "  collider = sphere({})", fmt_num(*r));
                }
                ColliderShape::Capsule { radius, length } => {
                    let _ = writeln!(
                        out,
                        "  collider = capsule(radius = {}, length = {})",
                        fmt_num(*radius),
                        fmt_num(*length)
                    );
                }
                ColliderShape::Cylinder { radius, height } => {
                    let _ = writeln!(
                        out,
                        "  collider = cylinder(radius = {}, height = {})",
                        fmt_num(*radius),
                        fmt_num(*height)
                    );
                }
            }
            match &sec.link_points {
                LinkPointsSpec::AllSixFaces => {
                    out.push_str("  link_points = all_six_faces()\n");
                }
                LinkPointsSpec::Sockets(sockets) => {
                    out.push_str("  link_points = [\n");
                    for sock in sockets {
                        let _ = writeln!(
                            out,
                            "    socket(id = {}, pos = {}, normal = {}),",
                            quote_str(&sock.id),
                            fmt_vec3(sock.pos),
                            fmt_vec3(sock.normal)
                        );
                    }
                    out.push_str("  ]\n");
                }
            }
            if let Some(y) = sec.strip_yield {
                let _ = writeln!(out, "  strip_yield = {}", fmt_num(y));
            }
            if let Some(keep) = &sec.strip_keep {
                let _ = writeln!(out, "  strip_keep = {keep}");
            }
            out.push_str("  kind = ");
            write_section_kind(out, &sec.kind);
            out.push_str("}\n");
        }
        Decl::Recipe(recipe) => {
            let _ = writeln!(out, "recipe {} {{", recipe.id);
            out.push_str("  inputs {\n");
            for (item, count) in &recipe.inputs {
                let _ = writeln!(out, "    {item} = {count}");
            }
            out.push_str("  }\n");
            out.push_str("  outputs {\n");
            for out_line in &recipe.outputs {
                let kw = match out_line.kind {
                    RecipeOutputKind::Item => "item",
                    RecipeOutputKind::Section => "section",
                };
                let _ = writeln!(out, "    {kw} {} = {}", out_line.id, out_line.count);
            }
            out.push_str("  }\n");
            if let Some(dur) = recipe.duration_secs {
                let _ = writeln!(out, "  duration = {}", fmt_duration(dur));
            }
            out.push_str("}\n");
        }
        Decl::Research(node) => {
            let _ = writeln!(out, "research {} {{", node.id);
            let _ = writeln!(out, "  name = {}", quote_str(&node.name));
            let _ = writeln!(out, "  description = {}", quote_str(&node.description));
            if !node.needs.is_empty() {
                out.push_str("  needs = ");
                write_slash_id_list(out, &node.needs);
                out.push('\n');
            }
            if node.repeats {
                out.push_str("  repeats = true\n");
            }
            if let Some(scale) = &node.repeat_scale {
                let _ = writeln!(out, "  repeat_scale = {}", format_expr(scale));
            }
            out.push_str("  cost {\n");
            for line in &node.cost {
                let _ = writeln!(
                    out,
                    "    {} x {} duration {}",
                    line.count,
                    line.item,
                    fmt_duration(line.duration_secs)
                );
            }
            out.push_str("  }\n");
            out.push_str("  effects = [\n");
            for eff in &node.effects {
                out.push_str("    ");
                write_call_expr(out, eff);
                out.push_str(",\n");
            }
            out.push_str("  ]\n");
            out.push_str("}\n");
        }
        Decl::Cargo(cargo) => {
            let _ = write!(out, "cargo {} ", cargo.id);
            write_cargo_body(out, &cargo.body, "");
            out.push('\n');
        }
        Decl::Asteroid(ast) => {
            let _ = writeln!(out, "asteroid {} {{", ast.id);
            let _ = writeln!(out, "  kind = {}", ast.kind);
            out.push_str("}\n");
        }
        Decl::World(handlers) => {
            out.push_str("world {\n");
            for handler in handlers {
                write_event_handler(out, handler, "  ");
            }
            out.push_str("}\n");
        }
        Decl::FactionProfile(fp) => {
            let _ = writeln!(out, "faction_profile {} {{", fp.id);
            let _ = writeln!(out, "  name = {}", quote_str(&fp.name));
            if !fp.name_variants.is_empty() {
                out.push_str("  name_variants = [");
                for (idx, nv) in fp.name_variants.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&quote_str(nv));
                }
                out.push_str("]\n");
            }
            out.push_str("  roles {\n");
            for (role_name, role) in &fp.roles {
                let _ = writeln!(out, "    {role_name} = {{");
                let _ = writeln!(
                    out,
                    "      colors = {{ top = {}, wall = {} }}",
                    fmt_surface_finish(&role.top),
                    fmt_surface_finish(&role.wall)
                );
                let _ = writeln!(out, "      style = {}", role.style);
                out.push_str("      blueprints = ");
                write_slash_id_list(out, &role.blueprints);
                out.push('\n');
                out.push_str("      cargo = ");
                write_slash_id_list(out, &role.cargo);
                out.push('\n');
                out.push_str("    }\n");
            }
            out.push_str("  }\n");
            out.push_str("}\n");
        }
        Decl::Ship(bp) => write_hull_blueprint(out, "ship", bp),
        Decl::Station(bp) => write_hull_blueprint(out, "station", bp),
        Decl::Job(job) => {
            let _ = writeln!(out, "job {} {{", job.id);
            let _ = writeln!(out, "  name = {}", quote_str(&job.name));
            let kind_str = match job.kind {
                JobKind::Delivery => "delivery",
                JobKind::Salvage => "salvage",
                JobKind::Escort => "escort",
                JobKind::Distress => "distress",
                JobKind::Bounty => "bounty",
                JobKind::Supply => "supply",
                JobKind::OwnStation => "own_station",
                JobKind::RaidShips => "raid_ships",
            };
            let _ = writeln!(out, "  kind = {kind_str}");
            let _ = writeln!(out, "  weight = {}", job.weight);
            if let Some(pf) = &job.player_filter {
                out.push_str("  player_filter = ");
                write_call_arg_value(out, pf);
                out.push('\n');
            }
            if !job.items.is_empty() {
                out.push_str("  items = ");
                write_slash_id_list(out, &job.items);
                out.push('\n');
            }
            if let Some(category) = job.category {
                let _ = writeln!(out, "  category = {}", category.keyword());
            }
            if let Some(qty) = job.qty {
                let _ = writeln!(out, "  qty = {}", fmt_int_range(qty));
            }
            if !job.targets.is_empty() {
                out.push_str("  targets = ");
                write_slash_id_list(out, &job.targets);
                out.push('\n');
            }
            let _ = writeln!(out, "  reward_cr = {}", format_expr(&job.reward_cr));
            out.push_str("}\n");
        }
        Decl::StartRole(sr) => {
            let _ = writeln!(out, "start_role {} {{", sr.id);
            let _ = writeln!(out, "  name = {}", quote_str(&sr.name));
            let _ = writeln!(out, "  icon = {}", sr.icon);
            let _ = writeln!(out, "  difficulty = {}", sr.difficulty);
            let _ = writeln!(out, "  description = {}", quote_str(&sr.description));
            let _ = writeln!(out, "  lore = {}", quote_str(&sr.lore));
            let _ = writeln!(out, "  ship = {}", sr.ship);
            let _ = writeln!(out, "  style = {}", sr.style);
            match &sr.cargo {
                CargoSpec::Ref(id) => {
                    let _ = writeln!(out, "  cargo = {id}");
                }
                CargoSpec::Inline(body) => {
                    out.push_str("  cargo ");
                    write_cargo_body(out, body, "  ");
                    out.push('\n');
                }
            }
            out.push_str("  goal {\n");
            let _ = writeln!(out, "    title = {}", quote_str(&sr.goal.title));
            out.push_str("    steps = [");
            for (idx, step) in sr.goal.steps.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{} = {} x {}", step.id, step.count, step.job);
            }
            out.push_str("]\n");
            out.push_str("  }\n");
            if !sr.grants.is_empty() {
                out.push_str("  grants = [");
                for (idx, grant) in sr.grants.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    write_call_expr(out, grant);
                }
                out.push_str("]\n");
            }
            out.push_str("}\n");
        }
        Decl::Encounter(enc) => {
            let _ = writeln!(out, "encounter {} {{", enc.id);
            let _ = writeln!(out, "  weight = {}", enc.weight);
            out.push_str("  player_filter = ");
            write_call_arg_value(out, &enc.player_filter);
            out.push('\n');
            out.push_str("  kind = ");
            write_call_expr(out, &enc.kind);
            out.push('\n');
            out.push_str("}\n");
        }
        Decl::Scenario(sc) => {
            let _ = writeln!(out, "scenario {} {{", sc.id);
            let _ = writeln!(out, "  name = {}", quote_str(&sc.name));
            let _ = writeln!(out, "  description = {}", quote_str(&sc.description));
            let _ = writeln!(out, "  role = {}", sc.role);
            let _ = writeln!(out, "  cubemap = {}", quote_str(&sc.cubemap));
            out.push_str("  world = ");
            write_call_expr_block(out, &sc.world, 2);
            out.push('\n');
            if let Some(brightness) = sc.skybox_brightness {
                let _ = writeln!(out, "  skybox_brightness = {}", fmt_num(brightness));
            }
            if let Some(thumbnail) = &sc.thumbnail {
                let _ = writeln!(out, "  thumbnail = {}", quote_str(thumbnail));
            }
            if let Some(keys) = &sc.keys {
                let keys: Vec<_> = keys.iter().map(|key| quote_str(key)).collect();
                let _ = writeln!(out, "  keys = [{}]", keys.join(", "));
            }
            if let Some(music) = &sc.music {
                out.push_str("  music = ");
                write_call_expr_block(out, music, 2);
                out.push('\n');
            }
            if !sc.watches.is_empty() {
                out.push_str("  watches = ");
                write_call_arg_value_block(out, &CallArgValue::List(sc.watches.clone()), 2);
                out.push('\n');
            }
            for handler in &sc.handlers {
                write_event_handler(out, handler, "  ");
            }
            out.push_str("}\n");
        }
    }
}
