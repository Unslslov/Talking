# Chrome Web Store · Talking 1.15.0

## English

**Talking · My Chrome**

Use Talking for Windows with your current Chrome profile. Ask Talking to find a tab, summarize a page, fill a form or point out the next step. Review prompts for actions that require your approval. Turn site access on or off from the extension popup.

Requires the Talking Windows app, local Chrome bridge registration and a configured model connection. Enabling access covers HTTP and HTTPS sites, including signed-in pages. The desktop app may send relevant page content to your selected model provider. Use a separate profile for sensitive work. Some pages, frames and controls are unsupported.

## Русский

**Talking · Мой Chrome**

Подключи профиль Chrome к Talking для Windows. Попроси найти вкладку, пересказать страницу, заполнить форму или показать следующий шаг. Проверяй действия, требующие подтверждения. Доступ к сайтам можно отключить в меню расширения.

Нужны приложение Talking для Windows, регистрация локального моста и подключение к модели. Доступ распространяется на сайты HTTP и HTTPS, включая страницы с открытой сессией. Talking может передавать содержимое страниц выбранной модели. Для конфиденциальной работы используй отдельный профиль. Некоторые страницы, фреймы и элементы недоступны.

## Review and permissions

Single purpose — connect user-directed browser tasks in Talking for Windows to the current Chrome profile.

- nativeMessaging connects to local.talking.chrome on this device.
- scripting reads page controls and performs requested interactions.
- Optional HTTP and HTTPS host access supports tasks across sites chosen at runtime. The user grants it in the popup and can revoke it.
- debugger temporarily attaches to the target tab for input dispatch and native browser dialog handling. Chrome may show an indicator. The extension detaches afterwards.
- downloads checks recent browser downloads for task results.
- tabGroups locates and updates tab groups on request.

All extension JavaScript is packaged locally. Model output supplies structured task data to predefined operations. Review all applicable dashboard categories including web history, website content, user activity, personal information and communications before submission. Complete the privacy declarations based on actual deployed behavior. Never give reviewers a personal key or browser profile.

Reviewer path — install the matching Windows release in a test profile, register the local bridge in Chrome settings, enable website access from the extension popup, open example.org and ask Talking to identify its heading. Revoke access and check that the popup reports the disabled state. Provide a working test connection or demonstration recording if required.
