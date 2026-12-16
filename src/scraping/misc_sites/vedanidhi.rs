use curation_utils::scraping::BrowserSession;
use serde_json::json;

pub fn get_logged_in_browser(user: &str, pass: &str, headless: bool) -> Result<BrowserSession, String> {
    let browser = BrowserSession::new_chrome(headless).map_err(|e| e.to_string())?;
    browser
        .get("https://vaakya.vedanidhi.in/login/")
        .map_err(|e| e.to_string())?;
    let _ = browser.execute_script(
        "document.getElementById('username').value = arguments[0]; \
         document.getElementById('password').value = arguments[1]; \
         document.getElementById('submit_button').click();",
        vec![json!(user), json!(pass)],
    );
    browser
        .get("https://vaakya.vedanidhi.in/browse/?lang=En")
        .map_err(|e| e.to_string())?;
    Ok(browser)
}
