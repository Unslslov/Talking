# Подготовка к Chrome Web Store

1. Собери изображения командой `node check/store.mjs` из native после установки Playwright Chromium. Запусти `python store/package.py` из корня. Загружается только Talking-Chrome-1.15.0.zip, внутри manifest.json лежит в корне. Архив материалов для разработчика загружать как расширение нельзя.
2. Создай кабинет разработчика и черновик. До отправки на проверку проверь идентификатор магазина. В ZIP намеренно нет поля key. Chrome Web Store назначает свой идентификатор. Возьми публичный ключ из кабинета, обнови key в chrome_extension/manifest.json для локальной версии и пересобери Talking. Повторно зарегистрируй мост в тестовом профиле. Убедись, что allowed_origins разрешает именно идентификатор магазина. Не расширяй разрешение на другие расширения.
3. Проверь тексты LISTING.md и сведения о данных в PRIVACY.md. В поле политики укажи https://github.com/Unslslov/Talking/blob/main/store/PRIVACY.md и проверь доступность без входа в аккаунт. Подготовь доступ к тестовой версии приложения для проверки.
4. Приложи promo.png и локализованные снимки access-en.png, access-ru.png. Заполни обоснования разрешений, раздел конфиденциальности и сведения о распространении. Выполни проверку на установленном из магазина расширении до публичного выпуска.

[Изображения](https://developer.chrome.com/docs/webstore/images) · [Подготовка ZIP](https://developer.chrome.com/docs/webstore/prepare) · [Ключ расширения](https://developer.chrome.com/docs/extensions/reference/manifest/key) · [Конфиденциальность](https://developer.chrome.com/docs/webstore/cws-dashboard-privacy)
