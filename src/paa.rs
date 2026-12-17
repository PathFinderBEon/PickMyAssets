// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecture des textures DayZ .paa (DXT1/DXT5, LZO, swizzle des _nohq / _smdi).

use crate::langue::tr;

fn u16le(d: &[u8], o: usize) -> Option<usize> { Some(*d.get(o)? as usize | (*d.get(o + 1)? as usize) << 8) }

struct Mip<'a> { w: usize, h: usize, lzo: bool, data: &'a [u8] }

fn lire(d: &[u8]) -> Result<(u16, Option<[u8; 4]>, Vec<Mip<'_>>), String> {
    let court = || tr("fichier tronqué", "truncated file").to_string();
    let typ = u16le(d, 0).ok_or_else(court)? as u16;
    if !matches!(typ, 0xFF01 | 0xFF05) { return Err(format!("{} : {typ:04X}", tr("type PAA non géré", "unsupported PAA type"))); }
    let (mut o, mut swiz) = (2, None);
    while d.get(o..o + 4) == Some(b"GGAT") {
        let l = u32::from_le_bytes(d.get(o + 8..o + 12).ok_or_else(court)?.try_into().unwrap()) as usize;
        let v = d.get(o + 12..(o + 12).saturating_add(l)).ok_or_else(court)?;
        if d.get(o + 4..o + 8) == Some(b"ZIWS") && l == 4 { swiz = Some([v[0], v[1], v[2], v[3]]); }
        o += 12 + l;
    }
    o += 2 + u16le(d, o).ok_or_else(court)? * 3;
    let mut mips = Vec::new();
    while let (Some(w), Some(h)) = (u16le(d, o), u16le(d, o + 2)) {
        if w & 0x7FFF == 0 || h == 0 { break; }
        let Some(t) = d.get(o + 4..o + 7) else { break };
        let n = t[0] as usize | (t[1] as usize) << 8 | (t[2] as usize) << 16;
        let Some(data) = d.get(o + 7..o + 7 + n) else { break };
        mips.push(Mip { w: w & 0x7FFF, h, lzo: w & 0x8000 != 0, data });
        o += 7 + n;
    }
    if mips.is_empty() { return Err(tr("aucune image dans le PAA", "no image in this PAA").into()); }
    Ok((typ, swiz, mips))
}

pub fn dimensions(d: &[u8]) -> Option<(usize, usize)> { lire(d).ok().map(|(_, _, m)| (m[0].w, m[0].h)) }

/// Rend la plus petite image d'au moins « mini » pixels de côté : (largeur, hauteur, RGBA).
pub fn decoder(d: &[u8], mini: usize) -> Result<(u32, u32, Vec<u8>), String> {
    let (typ, swiz, mips) = lire(d)?;
    let m = mips.iter().rev().find(|m| m.w.max(m.h) >= mini).unwrap_or(&mips[0]);
    let bloc = if typ == 0xFF01 { 8 } else { 16 };
    let attendu = m.w.div_ceil(4) * m.h.div_ceil(4) * bloc;
    let tampon;
    let data = if m.lzo { tampon = lzo(m.data, attendu)?; &tampon[..] } else { m.data };
    if data.len() < attendu { return Err(tr("image PAA incomplète", "incomplete PAA image").into()); }
    let mut px = dxt(data, m.w, m.h, typ == 0xFF05);
    if let Some(s) = swiz {
        // ordre du fichier : A, R, G, B ; 0-3 = canal, 4-7 = canal inversé, 8 = plein, 9 = vide
        for p in px.chunks_exact_mut(4) {
            let src = [p[3], p[0], p[1], p[2]];
            let c = |v: u8| match v { 0..=3 => src[v as usize], 4..=7 => 255 - src[v as usize - 4], 9 => 0, _ => 255 };
            (p[0], p[1], p[2], p[3]) = (c(s[1]), c(s[2]), c(s[3]), 255);
        }
    }
    Ok((m.w as u32, m.h as u32, px))
}

fn dxt(d: &[u8], w: usize, h: usize, dxt5: bool) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let pas = if dxt5 { 16 } else { 8 };
    for (i, b) in d.chunks_exact(pas).take(w.div_ceil(4) * h.div_ceil(4)).enumerate() {
        let (bx, by) = (i % w.div_ceil(4) * 4, i / w.div_ceil(4) * 4);
        let c = &b[pas - 8..];
        let (c0, c1) = (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]));
        let rgb = |v: u16| {
            let (r, g, b) = ((v >> 11) as u32, (v >> 5 & 63) as u32, (v & 31) as u32);
            [r * 255 / 31, g * 255 / 63, b * 255 / 31]
        };
        let (a, z) = (rgb(c0), rgb(c1));
        let mel = |p: u32, q: u32| { let n = p + q; [0, 1, 2].map(|k| ((a[k] * p + z[k] * q) / n) as u8) };
        let quatre = dxt5 || c0 > c1;
        let pal = [mel(1, 0), mel(0, 1), if quatre { mel(2, 1) } else { mel(1, 1) }, if quatre { mel(1, 2) } else { [0; 3] }];
        let idx = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        let (a0, a1) = (b[0] as u32, b[1] as u32);
        let ia = if dxt5 { u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]) } else { 0 };
        for y in 0..4 { for x in 0..4 {
            if bx + x >= w || by + y >= h { continue; }
            let n = y * 4 + x;
            let k = (idx >> (2 * n) & 3) as usize;
            let alpha = if dxt5 {
                match (ia >> (3 * n) & 7) as u32 {
                    0 => a0, 1 => a1,
                    j if a0 > a1 => ((8 - j) * a0 + (j - 1) * a1) / 7,
                    6 => 0, 7 => 255,
                    j => ((6 - j) * a0 + (j - 1) * a1) / 5,
                }
            } else if !quatre && k == 3 { 0 } else { 255 };
            let o = ((by + y) * w + bx + x) * 4;
            out[o..o + 3].copy_from_slice(&pal[k]);
            out[o + 3] = alpha as u8;
        } }
    }
    out
}

fn lzo(d: &[u8], taille: usize) -> Result<Vec<u8>, String> {
    #[allow(non_snake_case)]
    let E = tr("LZO invalide", "invalid LZO data");
    let mut out: Vec<u8> = Vec::with_capacity(taille);
    let mut i = 0;
    let lit = |i: &mut usize| -> Result<usize, String> { let v = *d.get(*i).ok_or(E)?; *i += 1; Ok(v as usize) };
    let long = |i: &mut usize, t: usize, base: usize| -> Result<usize, String> {
        if t != 0 { return Ok(t); }
        let mut n = base;
        loop { let v = lit(i)?; if v != 0 { return Ok(n + v); } n += 255; if n > 1 << 28 { return Err(E.into()); } }
    };
    let copie = |i: &mut usize, n: usize, out: &mut Vec<u8>| -> Result<(), String> {
        out.extend_from_slice(d.get(*i..*i + n).ok_or(E)?); *i += n; Ok(())
    };
    let mut etat = 0;
    if *d.first().ok_or(E)? > 17 {
        let n = lit(&mut i)? - 17;
        copie(&mut i, n, &mut out)?;
        etat = n.min(4);
    }
    loop {
        let t = lit(&mut i)?;
        let (dist, len, suite);
        if t < 16 {
            if etat == 0 {
                let n = long(&mut i, t, 15)? + 3;
                copie(&mut i, n, &mut out)?;
                etat = 4;
                continue;
            }
            let b = lit(&mut i)?;
            (dist, len) = if etat == 4 { ((t >> 2) + (b << 2) + 0x801, 3) } else { ((t >> 2) + (b << 2) + 1, 2) };
            suite = t & 3;
        } else if t >= 64 {
            let b = lit(&mut i)?;
            (dist, len, suite) = ((t >> 2 & 7) + (b << 3) + 1, (t >> 5) + 1, t & 3);
        } else if t >= 32 {
            len = long(&mut i, t & 31, 31)? + 2;
            let v = lit(&mut i)? | lit(&mut i)? << 8;
            (dist, suite) = ((v >> 2) + 1, v & 3);
        } else {
            len = long(&mut i, t & 7, 7)? + 2;
            let v = lit(&mut i)? | lit(&mut i)? << 8;
            let q = ((t & 8) << 11) + (v >> 2);
            if q == 0 { return Ok(out); }
            (dist, suite) = (q + 0x4000, v & 3);
        }
        if dist > out.len() || out.len() + len > taille + 64 { return Err(E.into()); }
        for _ in 0..len { out.push(out[out.len() - dist]); }
        copie(&mut i, suite, &mut out)?;
        etat = suite;
    }
}
