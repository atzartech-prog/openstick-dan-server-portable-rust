use crate::html::h;

pub struct ChartSeries<'a> {
    pub name: &'a str,
    pub color: &'a str,
    pub data: &'a [f64],
}

pub fn render_svg_chart(
    title: &str,
    labels: &[String],
    series: &[ChartSeries<'_>],
    unit: &str,
) -> String {
    let w = 560.0f64;
    let h_px = 150.0f64;
    let pl = 38.0f64;
    let pr = 10.0f64;
    let pt = 12.0f64;
    let pb = 22.0f64;
    let pw = w - pl - pr;
    let ph = h_px - pt - pb;

    let mut max_v = 0.0f64;
    for s in series {
        for &v in s.data {
            if v > max_v {
                max_v = v;
            }
        }
    }
    if max_v <= 0.0 {
        max_v = 1.0;
    }

    let n = labels.len();
    let mut out = format!("<div class=\"card\"><h2>{}</h2>", h(title));
    if n == 0 {
        out.push_str("<div class=\"k\">Belum ada sampel data.</div></div>");
        return out;
    }

    out.push_str(&format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:auto;display:block\">",
        w as i32, h_px as i32
    ));

    for frac in [0.0f64, 0.5, 1.0] {
        let y = pt + ph - (frac * ph);
        let val = ((max_v * frac) * 10.0).round() / 10.0;
        let lbl = format!("{}{}", fmt_num(val), unit);
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{:.1}\" x2=\"{}\" y2=\"{:.1}\" stroke=\"#334155\" stroke-dasharray=\"2,3\"/>",
            pl, y, w - pr, y
        ));
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{:.1}\" fill=\"#94a3b8\" font-size=\"9\" text-anchor=\"end\">{}</text>",
            pl - 4.0,
            y + 3.0,
            h(&lbl)
        ));
    }

    for s in series {
        let cnt = s.data.len();
        if cnt == 0 {
            continue;
        }
        let mut pts = Vec::with_capacity(cnt);
        let mut first_pt = (0.0, 0.0);
        for (i, &val) in s.data.iter().enumerate() {
            let x = if cnt > 1 {
                pl + (i as f64 / (cnt - 1) as f64) * pw
            } else {
                pl + pw / 2.0
            };
            let clamped = val.max(0.0).min(max_v);
            let y = pt + ph - (clamped / max_v) * ph;
            if i == 0 {
                first_pt = (x, y);
            }
            pts.push(format!("{:.1},{:.1}", x, y));
        }
        out.push_str(&format!(
            "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"2\" points=\"{}\"/>",
            h(s.color),
            pts.join(" ")
        ));
        if cnt == 1 {
            out.push_str(&format!(
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.5\" fill=\"{}\"/>",
                first_pt.0,
                first_pt.1,
                h(s.color)
            ));
        }
    }

    let idxs: Vec<usize> = if n > 2 {
        vec![0, (n - 1) / 2, n - 1]
    } else if n == 2 {
        vec![0, 1]
    } else {
        vec![0]
    };

    for i in idxs {
        let x = if n > 1 {
            pl + (i as f64 / (n - 1) as f64) * pw
        } else {
            pl + pw / 2.0
        };
        let anc = if i == 0 {
            "start"
        } else if i == n - 1 {
            "end"
        } else {
            "middle"
        };
        out.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{}\" fill=\"#94a3b8\" font-size=\"9\" text-anchor=\"{}\">{}</text>",
            x,
            h_px - 5.0,
            anc,
            h(&labels[i])
        ));
    }

    out.push_str("</svg><div class=\"acts\" style=\"font-size:11px;margin-top:4px\">");
    for s in series {
        let last = s.data.last().copied().unwrap_or(0.0);
        out.push_str(&format!(
            "<span style=\"color:{}\">● {}: <b>{}{}</b></span>",
            h(s.color),
            h(s.name),
            h(&fmt_num(last)),
            h(unit)
        ));
    }
    out.push_str("</div></div>");
    out
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 0.005 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.2}", v)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}
