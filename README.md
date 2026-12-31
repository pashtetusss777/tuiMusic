<p align="center">
  <img src="docs/banner.png" width="100%" alt="[tuiMusic] — виджет текущего трека для OBS Studio">
</p>

<p align="center">
  <a href="https://github.com/pashtetusss777/tuiMusic/releases/latest"><strong>Скачать tuiMusic</strong></a> ·
  <a href="#obs">Настроить OBS</a> ·
  <a href="#youtube">Подключить сайты</a> ·
  <a href="#build">Собрать из исходников</a>
</p>

<p align="center">
  <a href="https://github.com/pashtetusss777/tuiMusic/actions/workflows/build.yml"><img alt="Статус сборки" src="https://github.com/pashtetusss777/tuiMusic/actions/workflows/build.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Лицензия MIT" src="https://img.shields.io/badge/license-MIT-b9afff?style=flat-square&labelColor=292451"></a>
</p>

**tuiMusic** показывает в эфире обложку, исполнителя, название трека и живой спектр. Цвета берутся с обложки, длинные названия плавно прокручиваются. Через пять секунд паузы карточка исчезает из OBS.

**Spotify Desktop · SoundCloud · Яндекс Музыка · YouTube Music · YouTube**

<p align="center">
  <img src="docs/solid.png" width="600" alt="Однотонный фон, обложка, название трека, спектр и шкала времени">
  <br><sub>Обычный фон · 600 × 120</sub>
</p>
<p align="center">
  <img src="docs/gradient.png" width="600" alt="Тот же трек на градиентном фоне">
  <br><sub>Градиентный фон · <code>?gradient</code></sub>
</p>

<a id="obs"></a>
## Запуск в OBS

1. Скачай [архив для своей системы](https://github.com/pashtetusss777/tuiMusic/releases/latest), распакуй его и запусти **tuiMusic**.
2. В OBS выбери **Источники → + → Браузер**. Оставь «Локальный файл» выключенным.
3. Скопируй адрес ниже. Укажи ширину **600**, высоту **120** и частоту **60 FPS**.
4. Включи трек в Spotify Desktop или [подключи браузерный плеер](#youtube). Окно предпросмотра можно скрыть в трей. Оставь приложение запущенным.

```text
http://127.0.0.1:17834/
```

Для градиента добавь `?gradient` в конец адреса. Для прозрачного фона добавь в пользовательский CSS источника `#card { background: transparent !important; }`. При масштабировании сохраняй пропорции **5:1**, например 1200 × 240.

Окно перетаскивается левой кнопкой мыши. Правая открывает меню: скопировать адрес, закрепить поверх окон, скрыть или выйти. Надпись «Жду музыку» видна только в предпросмотре. Звук для трансляции добавляется в OBS отдельно.

| Система | Что понадобится |
|---|---|
| Windows 11 x64 | `tuiMusic.exe` и [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Для сборок MSVC из GitHub Actions нужен [Visual C++ Redistributable x64](https://aka.ms/vs/17/release/vc_redist.x64.exe). Если в архиве есть DLL, оставь её рядом с EXE. |
| Linux x64 | Графическая сессия с D-Bus, GTK 3 и WebKitGTK 4.1. Для спектра Spotify — PipeWire ≥ 0.3.65 или PulseAudio ≥ 15. Для трея — поддержка StatusNotifierItem. |
| macOS 14.2+ · Intel и Apple Silicon | Распакуй `tuiMusic-macos-universal.zip`, перенеси `tuiMusic.app` в «Программы» и открой. Для Spotify нужны разрешения «Автоматизация» и захват системного аудио. Приложение подписано локально, без нотариального заверения Apple. |

<details>
<summary>Linux · запуск на Ubuntu 24.04</summary>

```sh
sudo apt install libgtk-3-0t64 libwebkit2gtk-4.1-0
tar --keep-old-files -xzf tuiMusic-linux-x64.tar.gz
./tuiMusic-linux-x64/tuiMusic
```

С версии 3.1 архив содержит отдельную папку. Для 3.0 распакуй архив в пустой каталог. В GNOME для трея может понадобиться расширение AppIndicator. На нативном Wayland пункт «Поверх всех окон» скрыт: закрепи окно через меню оконного менеджера, если он это позволяет. Запускай виджет и Spotify от одного пользователя.
</details>

<a id="youtube"></a>
## Откуда берётся музыка

| Источник | Когда попадает в эфир |
|---|---|
| Spotify Desktop | Автоматически при воспроизведении на компьютере. Авторизация через Spotify API не нужна. |
| [SoundCloud](https://soundcloud.com/) | Автоматически в браузере после установки скрипта. |
| [Яндекс Музыка](https://music.yandex.ru/) | Автоматически в браузере. Поддерживаются домены `.ru`, `.com`, `.kz`, `.by` и `.uz`. |
| YouTube Music | Автоматически после установки скрипта. |
| YouTube | Только после нажатия **«В OBS»** под конкретным роликом. Повторный клик снимает его с эфира. Переход и автовоспроизведение следующего ролика сбрасывают выбор. |

**Zen / Firefox:** установи [Violentmonkey](https://addons.mozilla.org/firefox/addon/violentmonkey/), затем [открой скрипт tuiMusic](https://raw.githubusercontent.com/pashtetusss777/tuiMusic/main/tuiMusic.user.js). Подтверди установку, разреши доступ к музыкальным сайтам и подключение к `127.0.0.1`, затем обнови вкладки. Для новых сайтов обнови и приложение, и скрипт до версии **3.1**. Если раньше стоял скрипт MusicWidget, отключи его.

Выбранное вручную видео имеет приоритет, пока играет. В остальных случаях виден плеер, в котором последним запустили или возобновили воспроизведение.

**Если время идёт, а спектр стоит:** нажми на страницу плеера и возобнови воспроизведение. Браузер, защита контента или внутренний плеер сайта могут ограничить анализ. При Spotify Connect на другом устройстве локального аудио тоже может не быть. В этих случаях виджет показывает доступные метаданные. Звуки игры, микрофона и уведомлений он не подмешивает.

<a id="build"></a>
## Сборка из исходников

Нужны [Rust stable](https://rustup.rs/) и системные инструменты сборки. На Windows используй MSVC с компонентами C++ и Windows SDK, на macOS — Xcode Command Line Tools. Для Ubuntu 24.04:

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev
```

```sh
git clone https://github.com/pashtetusss777/tuiMusic.git
cd tuiMusic
cargo test --locked
cargo build --release --locked
```

Результат — `target/release/tuiMusic` (`.exe` на Windows). Упаковка `.app` с описанием разрешений приведена в [GitHub Actions](.github/workflows/build.yml).

Для проверки скрипта и смены треков: `node --test tests/browser.test.cjs` (Node.js 22+).

<details>
<summary>Как устроен виджет и какие данные он передаёт</summary>

```mermaid
flowchart LR
    S[Spotify Desktop] --> M[Метаданные и FFT]
    M --> P[Выбор плеера]
    Y[SoundCloud, Яндекс Музыка, YouTube / Music] -->|POST /zen| P
    P -->|SSE /events| W[Виджет]
    W --> O[OBS]
    W --> D[Предпросмотр]
```

- [`src/media`](src/media) получает метаданные из Windows GSMTC, Linux MPRIS или через автоматизацию Spotify на macOS. Для анализа звука используется только процесс Spotify и его дочерние процессы.
- [`tuiMusic.user.js`](tuiMusic.user.js) анализирует звук вкладки через Web Audio. Скрипт отправляет метаданные, URL обложки, время и уровни частот на локальный адрес. Аудиозаписи не создаются.
- [`src/players.rs`](src/players.rs) выбирает активную сессию. [`src/server.rs`](src/server.rs) слушает только `127.0.0.1:17834`. Обложки могут загружаться с серверов Spotify, SoundCloud, Яндекса, YouTube и Google.
- [`src/widget.html`](src/widget.html) объединяет 56 частотных полос в 28 столбиков и сглаживает движение. Встроенный шрифт — JetBrains Mono Bold.

</details>

Код: [MIT](LICENSE) · Шрифт: [SIL Open Font License](assets/OFL.txt) · [Microsoft WebView2](assets/WebView2-LICENSE.txt)
