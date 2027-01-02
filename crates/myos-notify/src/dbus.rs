use gtk4::glib;
use std::path::PathBuf;

pub const INTROSPECTION_XML: &str = r#"
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities">
      <arg type="as" name="capabilities" direction="out"/>
    </method>
    <method name="Notify">
      <arg type="s" name="app_name" direction="in"/>
      <arg type="u" name="replaces_id" direction="in"/>
      <arg type="s" name="app_icon" direction="in"/>
      <arg type="s" name="summary" direction="in"/>
      <arg type="s" name="body" direction="in"/>
      <arg type="as" name="actions" direction="in"/>
      <arg type="a{sv}" name="hints" direction="in"/>
      <arg type="i" name="expire_timeout" direction="in"/>
      <arg type="u" name="id" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg type="u" name="id" direction="in"/>
    </method>
    <method name="GetServerInformation">
      <arg type="s" name="name" direction="out"/>
      <arg type="s" name="vendor" direction="out"/>
      <arg type="s" name="version" direction="out"/>
      <arg type="s" name="spec_version" direction="out"/>
    </method>
  </interface>
</node>"#;

#[derive(Debug, Clone)]
pub struct Notice {
    pub id: u32,
    pub replaces_id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    pub urgency: u8,
    pub timeout_ms: u32,
}

pub fn dnd_flag_path() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(dir).join("myos-notify.dnd")
}

pub fn is_dnd_suppressed(dnd_active: bool, urgency: u8) -> bool {
    dnd_active && urgency < 2
}

pub fn effective_timeout_ms(expire_timeout: i32, urgency: u8) -> u32 {
    if urgency >= 2 {
        return 0;
    }
    if expire_timeout > 0 {
        return expire_timeout as u32;
    }
    if expire_timeout == 0 {
        return 0;
    }
    4500
}

pub fn parse_notify_params(params: &glib::Variant, next_id: u32) -> Notice {
    let app_name = params.child_value(0).str().unwrap_or("").to_string();
    let replaces_id = params.child_value(1).get::<u32>().unwrap_or(0);
    let app_icon = params.child_value(2).str().unwrap_or("").to_string();
    let summary = params.child_value(3).str().unwrap_or("").to_string();
    let body = params.child_value(4).str().unwrap_or("").to_string();
    let hints = params.child_value(6);
    let urgency = glib::VariantDict::new(Some(&hints))
        .lookup_value("urgency", None)
        .and_then(|v| v.get::<u8>().or_else(|| v.get::<i32>().map(|x| x.clamp(0, 2) as u8)))
        .unwrap_or(1);
    let expire_timeout = params.child_value(7).get::<i32>().unwrap_or(-1);
    let id = if replaces_id > 0 { replaces_id } else { next_id };
    Notice {
        id,
        replaces_id,
        app_name,
        app_icon,
        summary,
        body,
        urgency,
        timeout_ms: effective_timeout_ms(expire_timeout, urgency),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_rules() {
        assert_eq!(effective_timeout_ms(-1, 1), 4500);
        assert_eq!(effective_timeout_ms(2200, 1), 2200);
        assert_eq!(effective_timeout_ms(0, 1), 0);
        assert_eq!(effective_timeout_ms(3000, 2), 0);
    }
    #[test]
    fn dnd_rules() {
        assert!(!is_dnd_suppressed(false, 1));
        assert!(is_dnd_suppressed(true, 1));
        assert!(!is_dnd_suppressed(true, 2));
    }
}
