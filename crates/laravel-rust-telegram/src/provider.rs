//! Service provider registering Telegram config and the [`Telegram`](crate::Telegram) service.
//!
//! PHP: `NotificationChannels\Telegram\TelegramServiceProvider`.

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::{Telegram, TelegramConfig};

/// Registers the `telegram` configuration section and [`Telegram`] singleton, validating
/// settings on application boot.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_telegram::TelegramServiceProvider;
///
/// let _builder = Application::configure().with_providers(|providers| {
///     providers.add(TelegramServiceProvider::new());
/// });
/// ```
///
/// In production (`APP_ENV=production`), the application refuses to boot without a valid
/// `TELEGRAM_BOT_TOKEN`. Outside production, the application boots without a token and reports
/// any missing-token error only when a send is attempted.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TelegramServiceProvider;

impl TelegramServiceProvider {
    /// Creates a new [`TelegramServiceProvider`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ServiceProvider for TelegramServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app: Container| async move {
            let config = app.config().section::<TelegramConfig>().clone();
            Ok(Telegram::from_config(&config))
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let production = app.config().app.env.is_production();
        let telegram = app.resolve::<Telegram>().await?;

        app.config()
            .section::<TelegramConfig>()
            .validate()
            .and_then(|()| telegram.check(production))
            .map_err(|err| laravel::abort_with(500, err.to_string()))
    }
}
