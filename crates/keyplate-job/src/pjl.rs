/// Sequenza standard HP/Konica Minolta UEL (Universal Exit Language).
pub const UEL: &[u8] = b"\x1B%-12345X";

/// Avvolge un payload PostScript 3 in una busta PJL completa pronta per TCP 9100.
pub fn wrap_postscript_job(job_name: &str, postscript_body: &[u8]) -> Vec<u8> {
    let safe_name: String = job_name
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .filter(|c| *c != '"')
        .collect();

    let header = format!("@PJL JOB NAME=\"{safe_name}\"\r\n@PJL ENTER LANGUAGE = POSTSCRIPT\r\n");
    let footer = format!("\r\n@PJL EOJ NAME=\"{safe_name}\"\r\n");

    let mut out =
        Vec::with_capacity(UEL.len() * 3 + header.len() + postscript_body.len() + footer.len());
    out.extend_from_slice(UEL);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(postscript_body);
    if !postscript_body.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(UEL);
    out.extend_from_slice(footer.as_bytes());
    out.extend_from_slice(UEL);
    out
}
