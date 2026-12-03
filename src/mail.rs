//! Mail (Laravel `Mail`, `Mailable`). Log + minimal SMTP drivers.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

#[derive(Clone, Default)]
pub struct Mail {
    pub from: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub html: String,
    pub text: String,
    pub reply_to: Option<String>,
    pub headers: Vec<(String, String)>,
}

impl Mail {
    pub fn new() -> Self {
        Mail::default()
    }
    pub fn to(mut self, addr: &str) -> Self {
        self.to.push(addr.to_string());
        self
    }
    pub fn cc(mut self, addr: &str) -> Self {
        self.cc.push(addr.to_string());
        self
    }
    pub fn bcc(mut self, addr: &str) -> Self {
        self.bcc.push(addr.to_string());
        self
    }
    pub fn from(mut self, addr: &str) -> Self {
        self.from = Some(addr.to_string());
        self
    }
    pub fn reply_to(mut self, addr: &str) -> Self {
        self.reply_to = Some(addr.to_string());
        self
    }
    pub fn subject(mut self, s: &str) -> Self {
        self.subject = s.to_string();
        self
    }
    pub fn html(mut self, s: &str) -> Self {
        self.html = s.to_string();
        self
    }
    pub fn text(mut self, s: &str) -> Self {
        self.text = s.to_string();
        self
    }
    pub fn header(mut self, k: &str, v: &str) -> Self {
        self.headers.push((k.to_string(), v.to_string()));
        self
    }

    fn render_body(&self) -> String {
        let from = self
            .from
            .clone()
            .unwrap_or_else(|| "no-reply@example.com".into());
        let mut msg = String::new();
        msg.push_str(&format!("From: {from}\r\n"));
        msg.push_str(&format!("To: {}\r\n", self.to.join(", ")));
        if !self.cc.is_empty() {
            msg.push_str(&format!("Cc: {}\r\n", self.cc.join(", ")));
        }
        if let Some(r) = &self.reply_to {
            msg.push_str(&format!("Reply-To: {r}\r\n"));
        }
        msg.push_str(&format!("Subject: {}\r\n", self.subject));
        msg.push_str("MIME-Version: 1.0\r\n");
        for (k, v) in &self.headers {
            msg.push_str(&format!("{k}: {v}\r\n"));
        }
        if !self.html.is_empty() {
            msg.push_str("Content-Type: text/html; charset=utf-8\r\n\r\n");
            msg.push_str(&self.html);
        } else {
            msg.push_str("Content-Type: text/plain; charset=utf-8\r\n\r\n");
            msg.push_str(&self.text);
        }
        msg
    }
}

/// A mailable defines how to build a `Mail`.
pub trait Mailable {
    fn build(&self, mail: Mail) -> Mail;
}

/// Mail transport.
pub trait Mailer: Send + Sync {
    fn send(&self, mail: &Mail) -> Result<(), String>;
}

/// Writes mail to the log (great for dev).
pub struct LogMailer;
impl Mailer for LogMailer {
    fn send(&self, mail: &Mail) -> Result<(), String> {
        crate::logging::info(&format!(
            "[mail] to={} subject={}\n{}",
            mail.to.join(","),
            mail.subject,
            mail.render_body()
        ));
        Ok(())
    }
}

/// Discard mail (tests).
pub struct NullMailer;
impl Mailer for NullMailer {
    fn send(&self, _mail: &Mail) -> Result<(), String> {
        Ok(())
    }
}

/// Minimal SMTP transport (no TLS).
pub struct SmtpMailer {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: String,
}

impl Mailer for SmtpMailer {
    fn send(&self, mail: &Mail) -> Result<(), String> {
        let addr = format!("{}:{}", self.host, self.port);
        let stream = TcpStream::connect(&addr).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .ok();
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut writer = stream;

        let read_line = |reader: &mut BufReader<TcpStream>| -> Result<String, String> {
            let mut line = String::new();
            reader.read_line(&mut line).map_err(|e| e.to_string())?;
            Ok(line)
        };

        read_line(&mut reader)?; // greeting
        let host = self.host.clone();
        writeln_crlf(&mut writer, &format!("EHLO {host}"))?;
        // read possibly multi-line 250
        loop {
            let line = read_line(&mut reader)?;
            if line.len() >= 4 && &line[3..4] == " " {
                break;
            }
            if line.len() < 4 {
                break;
            }
        }

        if let (Some(user), Some(pass)) = (&self.username, &self.password) {
            // AUTH LOGIN
            writeln_crlf(&mut writer, "AUTH LOGIN")?;
            read_line(&mut reader)?;
            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, user);
            writeln_crlf(&mut writer, &b64)?;
            read_line(&mut reader)?;
            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, pass);
            writeln_crlf(&mut writer, &b64)?;
            read_line(&mut reader)?;
        }

        let from = mail.from.clone().unwrap_or_else(|| self.from.clone());
        writeln_crlf(&mut writer, &format!("MAIL FROM:<{from}>"))?;
        read_line(&mut reader)?;
        let mut recipients = mail.to.clone();
        recipients.extend(mail.cc.clone());
        recipients.extend(mail.bcc.clone());
        for rcpt in &recipients {
            writeln_crlf(&mut writer, &format!("RCPT TO:<{rcpt}>"))?;
            read_line(&mut reader)?;
        }
        writeln_crlf(&mut writer, "DATA")?;
        read_line(&mut reader)?;
        let body = mail
            .render_body()
            .replace('\n', "\r\n")
            .replace("\r\r\n", "\r\n");
        writer
            .write_all(body.as_bytes())
            .map_err(|e| e.to_string())?;
        writer.write_all(b"\r\n.\r\n").map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        read_line(&mut reader)?;
        writeln_crlf(&mut writer, "QUIT")?;
        Ok(())
    }
}

fn writeln_crlf(w: &mut TcpStream, s: &str) -> Result<(), String> {
    w.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
    w.write_all(b"\r\n").map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())
}

/// `Mail::send`-style helper.
pub struct MailFacade;
impl MailFacade {
    pub fn send<M: Mailable>(mailer: &dyn Mailer, mailable: &M, base: Mail) -> Result<(), String> {
        let mail = mailable.build(base);
        mailer.send(&mail)
    }
}
