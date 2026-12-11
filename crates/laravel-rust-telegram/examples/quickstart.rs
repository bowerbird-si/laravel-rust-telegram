//! Quick start: builds a Telegram notification with Markdown lines and inline buttons.

use laravel_rust_telegram::{InlineButton, ParseMode, TelegramMessage};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let message = TelegramMessage::create("")
        .to(12345)
        .parse_mode(ParseMode::Markdown)
        .line("Hello there!")
        .line("Your invoice has been *PAID*.")
        .line("Thank you!")
        .button("View Invoice", "https://example.com/invoices/42")
        .inline_button(
            InlineButton::callback("Download PDF", "download_invoice_42").style("primary"),
            2,
        );

    let json = serde_json::to_string_pretty(&message.to_payload())?;
    println!("{json}");

    Ok(())
}
