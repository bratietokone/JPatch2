# Публичный сайт JPatch2 через Cloudflare Pages

**Основной GitHub-репозиторий `bratietokone/JPatch2` остаётся приватным.** На Cloudflare Pages отправляется **только** каталог `site/` плюс официальный исполняемый файл. Исходники, Git-история и техническая документация никогда не загружаются на публичную страницу.

## Перед первым запуском

1. Загрузите три предоставленных скриншота в приватный GitHub-репозиторий в папку `site/images/` с именами:
   - `single-update.png` — разовая установка;
   - `batch-update.png` — массовая установка;
   - `retry-dialog.png` — сообщение об ошибке и повторная попытка.
2. Создайте бесплатную учётную запись Cloudflare, если её ещё нет.
3. В Cloudflare откройте **Workers & Pages → Create application → Pages → Direct Upload**. Название проекта — `jpatch2` (или другое, если занято). Для первичного создания загрузите папку `site/`. Прямая ссылка на EXE заработает после успешного автоматизированного развёртывания.
4. В Cloudflare **Account API Tokens** создайте токен с разрешением **Account → Cloudflare Pages → Edit**. Дайте ему минимальную область доступа и никогда не вставляйте его в код.
5. Найдите **Cloudflare Account ID** в интерфейсе Cloudflare.
6. В GitHub `bratietokone/JPatch2`: **Settings → Secrets and variables → Actions → New repository secret**. Добавьте:
   - `CLOUDFLARE_API_TOKEN` — секретный Cloudflare API Token;
   - `CLOUDFLARE_ACCOUNT_ID` — ID Cloudflare аккаунта.

## Публикация

В GitHub откройте **Actions → Deploy public JPatch2 website → Run workflow** (ветка `main`).

Workflow:
1. Проверит, что все три скриншота находятся в `site/images/`.
2. Скачает `JPatch2.exe` из **приватного** GitHub Release по тегу в `site/release-version.txt`.
3. Проверит SHA-256 исполняемого файла по данным GitHub Releases API.
4. Отправит **только папку `site/`** в Cloudflare Pages.

Итоговый адрес покажет Cloudflare, обычно вида `https://jpatch2.pages.dev` (при доступности имени).

Для обновления публичного EXE измените `site/release-version.txt` и номер версии на странице `site/index.html`, затем запустите workflow снова.

### Важные ограничения

- **Не делайте приватный репозиторий публичным.**
- **Не загружайте в `site/` внутренние файлы, настоящие логи пользователей, пароли, токены и исходники.**
- Cloudflare Pages публикует все отправленные файлы из `site/`. Токен Cloudflare хранится только в секретах GitHub.
- GitHub Free достаточно: для приватного репозитория не требуется GitHub Pages.
- Не присылайте API Token в переписку.
