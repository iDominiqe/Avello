# Avello Native · журнал оптимизации 1.5.0 и разработки 1.6.0

Обновлено 18 декабря 2026 года. Инструкции в AI_HANDOFF.ru.md.

**Этапы 1–8 версии 1.5.0 завершены.** Разработка 1.6.0 начата; для ручных YouTube/Pinterest, реального переключения и новых сетевых прогонов нужен отдельный сеанс с тестовым профилем.

| Этап | Статус |
| --- | --- |
| 1. Мерцание | Исправлена лишняя вспышка при первом показе фоновой вкладки в локальном тесте. Остальные сценарии перечислены ниже |
| 2. Переключение вкладок | Завершён: повторные COM/Win32-вызовы устранены, замерены 2/10/30 вкладок (`O(1)` = 2 `set_visible` и 2 `set_memory_usage_level`, 0 `set_bounds` на переключение) |
| 3. Shield | Завершён: убраны лишние заимствования, аллокации URI/host на кеш-хитах и двойной проход правил в `Strict`, исправлен кеш `PING`; 334 вызова `WebResourceRequested` занимают ~`1,65`–`3,43` мс |
| 4. Открытие сайтов | Завершён: раздельно измерены старт, создание 1-го/2-го WebView и FCP; ускорен нативный показ (`308 → 33` мс), добавлены `warm_env` и безопасный DNS `preconnect` при переходе |
| 5. Память | Завершён: добавлена 3-уровневая адаптация сна к ОЗУ/лимитам (`Normal`/`Elevated`/`Critical`), защита `onbeforeunload`/`getDisplayMedia`/`RTCPeerConnection`/pending-загрузок/озвучки и сброс `idle` после split/звука |
| 6. Режимы | Завершён: экономия, баланс, турбо и игровой профиль объединены в `policy::Mode` без дублирования, добавлен сброс к исходным и проверена миграция старых `profile.json` |
| 7. Загрузка файлов | Завершён: усилена точная проверка границ `Content-Range`, многопоточный тест переведён на 2 МБ и 4 потока, проверены SHA-256, отмена, ETag, редиректы и cookie isolation |
| 8. Сравнение | Завершён: есть 3-прогонные локальные медианы для исходного Avello, нового Avello, Chrome и Edge на 5/30 вкладках |

## Исходная точка 1.4.0

Корень проекта — C:\Users\qrin1x\Desktop\Avello-Native. Файлы AvelloNative.exe и target/release/AvelloNative.exe совпадали до замеров. SHA-256 сборки — C248A522ED6916542B0020D2ED22D86439FF161C3EBE66781A97D7D6398819E4. В этой сессии передачи код и EXE не изменялись. Добавлены только два документа и записи тестового скрипта в target. Для предыдущей сборки 1.4.0 ранее прошли 76 тестов с --include-ignored.

Команды из корня проекта в PowerShell

```powershell
$env:PYTHONPATH = (Resolve-Path target/benchlib).Path
python benchmark.py Avello:5 Avello:5 Avello:5
```

Три новых временных профиля, по пять локальных страниц с 300 статьями. В каждом запуске загружено 5 из 5 страниц. Скрипт запрашивает режим Eco. Фактически применённые настройки профиля отдельно не проверялись.

| Прогон | Первый сигнал paint, мс | Рабочий набор, МиБ | Частная память, МиБ | CPU при замере после загрузки, % |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1712 | 505,9 | 477,4 | 0,064 |
| 2 | 1104 | 501,7 | 467,5 | 0,129 |
| 3 | 1352 | 501,3 | 473,0 | 0,129 |
| Медиана | 1352 | 501,7 | 473,0 | 0,129 |

Замеры включают запуск процесса и создание профиля. Данные скрипта в target/results.jsonl и target/events.jsonl. Нельзя делать вывод о скорости YouTube, переключения вкладок или наличии мерцания по этим трём запускам.

## Исходные наблюдения до изменений

- src/main.rs, Browser::activate вызывает layout(true) и проходит по всем вкладкам, включая уже скрытые. Проверить число реальных вызовов при обычном переключении и при выходе из разделения.
- Browser::create_view создаёт скрытый WebView, устанавливает фон оболочки, вызывает load_url и затем activate для активной страницы. Проверить момент появления первого кадра.
- src/paint.rs уже использует буфер и частичное обновление полосы загрузки. WM_ERASEBKGND уже обработан. Проверить полные перерисовки и фон WebView отдельно.
- src/shield.rs подписывается на все контексты HTTP и HTTPS. Стоимость обработчика ещё не измерена.
- src/downloads.rs уже содержит тест multi_thread_range_download_and_sha256. Хеш в тесте не доказывает проверку каждого пользовательского файла.

## Запись для следующего сеанса

Дата и этап · файлы и сборка · что изменено · сценарий и команды · результаты до и после · ограничения · следующее действие.

## Этап 1 · 18 декабря 2026

Изменены src/main.rs, src/first_frame.rs, src/design.rs, src/autofill.js и src/passwords.rs. Добавлен flicker_probe.py. При первом показе фонового WebView нативная подложка сохраняет цвет темы до сообщения о первой отрисовке и двух запросов animation frame. Запасной таймер скрывает её через 350 мс, если сообщение не пришло. Стиль WS_CLIPSIBLINGS ограничивает перекрытие. Повторные переключения и режим двух панелей не используют подложку.

Проверка на двух локальных страницах по 7000 блоков, с задержкой ответа 300 мс. На исходной версии при первом показе замечен переход от фона темы к #121212 и затем к странице. При повторных переключениях исходная версия также работала без вспышек. Окно было перекрыто во время повторного теста, поэтому для сравнения обеих версий использован PrintWindow. На контрольной сборке он зарегистрировал #121212 в тёмной теме. На новой в обеих темах наблюдался только цвет темы и затем страница. Время первого перехода в этих прогонах около 117–119 мс против 62–87 мс у контроля. Есть возможная цена за плавность. Это отдельные замеры, без вывода об общей скорости. 40 повторных переключений, восстановление после сворачивания и ещё два коротких прогона корневого EXE прошли без постороннего цвета.

Команды из корня проекта

    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored
    python flicker_probe.py target/release/AvelloNative.exe --capture --restore
    python flicker_probe.py target/release/AvelloNative.exe --capture --restore --light

76 тестов прошли. Контрольный EXE в target/release/Avello140-control.exe и AvelloNative-1.4.0-before-frame.exe. Рабочие AvelloNative.exe и target/release/AvelloNative.exe имеют SHA-256 F2EF347F203527BFD793B2687DC6F40A717F48B3A488E5409F73003E7EAAB77E. Версия осталась 1.4.0 до общего выпуска. ZIP и GitHub не обновлялись.

Ограничения. Тест проверяет цвет в центре окна с дискретной выборкой, поэтому возможны пропуски коротких кадров. Не проверены реальные YouTube и Pinterest, пробуждение визуально и разделённое окно после правки. Отдельно проверить быстрый выбор вкладки до загрузки документа и PDF, где возможен запасной таймер. Не считать это устранением всех причин мерцания.

## Этап 2 · 18 декабря 2026

Изменены `src/view_state.rs` и `src/main.rs` (на базе `src/view_state.rs` после `BeforeTabs.exe`). Сборка — `AvelloNative.exe` и `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `C202A00FF8663AAC448B393D5B7BB1873C6C3D26F20A4D50DA41FDAE6ECDF2C6` (контроль этапа 1 сохранился в `target/release/BeforeTabs.exe`, SHA-256 `F2EF347F203527BFD793B2687DC6F40A717F48B3A488E5409F73003E7EAAB77E`).

Что изменено:
- В `src/view_state.rs`: `ViewState::hidden(area)` теперь задаёт `low: Some(false)` (новый WebView2 стартует с `Normal`), убирая лишний `set_memory_usage_level(Normal)` при первом показе активной вкладки; `Tab::hide` синхронизирует `want_low = saver && !prefs.protected(&self.url)` без повторного парсинга URL на уже скрытых обычных вкладках; добавлены атомарные счётчики реальных COM-вызовов и опциональная запись в файл при заданной `AVELLO_VIEW_TRACE`.
- В `src/main.rs`: `Browser::activate` пропускает полный `layout(true)` при неизменных `area` и отсутствии split/popup (включая открытые боковые панели, панель поиска `Ctrl+F`, закрытие и создание активной вкладки); добавлено отслеживание `shown_id` на `Browser`, чтобы закрытие активной вкладки с открытым `Ctrl+F` запускало поиск на открывшейся соседней вкладке; в `Browser::layout` добавлено кеширование геометрии и видимости дочерних `HWND` (`self.edit`, `search_edit`, `find.edit`) для исключения лишних `MoveWindow`/`ShowWindow`; в `Event::Background` добавлен `self.redraw()`.

Сценарий и команды (PowerShell, корень проекта):

    cargo check --offline --tests
    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored
    python flicker_probe.py target/release/BeforeTabs.exe --capture --tabs 2   # также --tabs 10 и --tabs 30
    $env:AVELLO_VIEW_TRACE='target/trace-N.txt'; python flicker_probe.py target/release/AvelloNative.exe --capture --tabs N
    python flicker_probe.py target/release/AvelloNative.exe --capture --restore --light --tabs 2
    git diff --check

Результаты до и после (локальные тяжёлые страницы, 21 переключение `--capture`):
- 2 вкладки: `BeforeTabs.exe` — первый `261,2` мс, медиана `91,75` мс, p95 `147,7` мс; `AvelloNative.exe` (новая сборка) — первый `110,9` мс, медиана `61,3` мс, p95 `92,2` мс (светлая тема + сворачивание: первый `107,8` мс, медиана `60,2` мс, p95 `61,9` мс, `Restore: pass`). Вызовы COM с `AVELLO_VIEW_TRACE` (22 `activate`: 1 старт + 21 клик): `set_visible=43`, `set_bounds=0`, `set_memory=43` (`2` `set_visible` + `2` `set_memory` + `0` `set_bounds` на переключение).
- 10 вкладок: `BeforeTabs.exe` — первый `303,2` мс, медиана `94,1` мс, p95 `117,1` мс; `AvelloNative.exe` — первый `214,5` мс, медиана `69,1` мс, p95 `91,0` мс. Вызовы COM: `set_visible=43`, `set_bounds=0`, `set_memory=51` (9 фоновых при старте + по 2 на переключение).
- 30 вкладок: `BeforeTabs.exe` (2 прогона) — первый `114,7 / 157,5` мс, медиана `63,0 / 78,15` мс, p95 `72,1 / 103,3` мс; `AvelloNative.exe` — первый `128,0` мс, медиана `61,75` мс, p95 `80,5` мс (в промежуточной сборке до доработок наблюдался одиночный прогон `112,3` мс и повторный `59,9` мс из-за фоновой инициализации 30 вкладок). Вызовы COM: `set_visible=43`, `set_bounds=0`, `set_memory=71` (29 фоновых при старте + по 2 на переключение).
- Во всех прогонах: `Total unexpected transitions: 0`. Все **80** тестов с `--include-ignored` прошли (`3.29s`), включая новые тесты `view_state::tests::fresh_hidden_view_reveal_skips_redundant_memory_and_bounds` и `view_state::tests::reorder_keeps_view_state_with_tab`, а также живой `runtime_test::sleep_and_resume`.

Ограничения. Живой трассировкой с `AVELLO_VIEW_TRACE` проверено простое переключение вкладок; интерактивное переключение в split-режиме (`Ctrl+Shift+S`), закрытие с активным `Ctrl+F` и реальная работа на YouTube/Pinterest проверялись только анализом кода и юнит/runtime-тестами (без отдельного UI-сценария автотестом). В `BeforeTabs.exe` счётчики `AVELLO_VIEW_TRACE` отсутствовали — число вызовов для контроля следует из инспекции исходного прохода по `self.tabs`.

Следующее действие: этап 3 — измерить стоимость `WebResourceRequested` в `src/shield.rs` на странице с множеством ресурсов и сократить лишнюю работу без ослабления правил.

## Этап 3 · 18 декабря 2026

Изменены `src/shield.rs` и `src/main.rs`. Сборка — `AvelloNative.exe` и `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `878E858F4B92F5BB427258FA05FB02E3B2D236F4A5AFCD33ADD9CCC5ED5C5E83` (контроль этапа 2 сохранён в `target/release/BeforeShield.exe`, SHA-256 `C202A00FF8663AAC448B393D5B7BB1873C6C3D26F20A4D50DA41FDAE6ECDF2C6`).

Что изменено:
- В `src/shield.rs` (`WebResourceRequested`): ранний выход для `FONT` вынесен до заимствований `rules`/`page`, убрано повторное заимствование `RefCell` на каждом запросе, `Sec-Fetch-Dest` проверяется без аллокации `String`, а `PWSTR` URI и lowercase хоста (до `512`/`256` байт ASCII) разбираются на стеке без heap-аллокаций.
- В `Page` и `Rules`: при `navigate` предвычисляются `site_root` (`psl::domain_str`) и `is_youtube`, добавлен 1-слотовый MRU `last` поверх `HashMap<Arc<str>, [bool; 3]>`, кеш `256` доменов переведён с полного `clear()` на FIFO-вытеснение (`order: VecDeque<Arc<str>>`).
- Объединён расчёт уровней `[bool; 3]` (`evaluate_host_tiers`) для `[normal, strict_script_xhr, strict_ping]`: в режиме `Strict` убран двойной проход `ads`/`tracking`/`psl` на cache miss и исправлена ошибка кеша, при которой `PING` на companion-хост (например `github.githubassets.com`) мог получать решение `SCRIPT` вместо блокировки `PING`; добавлена опциональная трассировка `AVELLO_SHIELD_TRACE`.

Сценарий и команды (PowerShell, корень проекта):

    cargo check --offline --tests
    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored --nocapture
    python shield_probe.py target/release/BeforeShield.exe Balanced 3   # также Strict 3 и новой сборки
    $env:AVELLO_SHIELD_TRACE='target/shield-trace.txt'; python shield_probe.py target/release/AvelloNative.exe Balanced 1
    git diff --check

Результаты до и после:
- Микробенчмарк `shield::decision_cost` (100 тыс. решений): `Balanced cached=false` `18,1083` мс → `17,2594` мс; `Balanced cached=true` `7,6275` мс → `6,0025` мс (`-21,3%`); новый замер `Strict` (1000+1000 списков): `cached=false` `39,1796` мс, `cached=true` `6,6824` мс.
- Локальная страница с `331` подресурсом (`220` PNG + `40` JS + `40` `fetch` + `1` аудио `<audio>` + `30` заблокированных ad/tracker URL), по `3` прогона в новых временных профилях:
  - `Balanced`: `BeforeShield.exe` — медиана загрузки `975` мс (`wall 1607` мс); новая `AvelloNative.exe` — `795` мс (`wall 1301` мс); `js=40/40`, `api=40/40`, `blocked=30/30`, `media=1/1`, `imgs=220`. По `AVELLO_SHIELD_TRACE`: `334` вызова, `blocked=30`, `doc_skip=1`, суммарное время внутри `WebResourceRequested` = `1652,60` мкс (`1,65` мс).
  - `Strict`: `BeforeShield.exe` — медиана загрузки `423` мс (`wall 757` мс); новая `AvelloNative.exe` — `498` мс (`366`/`498`/`680` мс, `wall 835` мс — разброс холодного старта нового WebView-профиля); `js=0`, `api=0`, `imgs=220/220`, `blocked=30/30` (всего `110` HTTP 403 по трассе: `30` ad/tracker + `40` JS + `40` `fetch`), `media=1/1`, суммарное время в `WebResourceRequested` = `3428,70` мкс (`3,43` мс).
- Все **80** тестов с `--include-ignored` прошли (`2.41s`), включая `shield::live_lists` (`ads 48667, tracking 43679`), `shield::cached_decisions` (расширен проверкой `Strict` + `PING`) и `runtime_test::sleep_and_resume`.

Ограничения. Замер `AVELLO_SHIELD_TRACE` на живом `YouTube` с переменной `AVELLO_LIVE_YOUTUBE` (и реальный Pinterest в UI) не запускался; проверка медиа выполнялась на локальном `<audio>` WAV-потоке и юнит-тестах `/videoplayback`. В `Strict`-прогоне `shield_probe.py` сравнение `423` мс vs `498` мс ограничено шумом холодного запуска профиля (сам обработчик занимает `3,43` мс).

Следующее действие: этап 4 — измерить холодный и повторный старт открытия сайтов, создание WebView и первую отрисовку, и оценить ограниченный `preconnect`.

## Этап 4 · 18 декабря 2026

Добавлен `src/preconnect.rs`, изменён `src/main.rs`. Сборка — `AvelloNative.exe` и `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `52817B6358E34EE66031EF32E6F50430B45AACFF54383800180DC45D651608A9` (контроль этапа 3 сохранён в `target/release/BeforePageOpen.exe`, SHA-256 `878E858F4B92F5BB427258FA05FB02E3B2D236F4A5AFCD33ADD9CCC5ED5C5E83`).

Что изменено и исследовано:
- В `src/main.rs`: сразу после `ShowWindow(h, SW_SHOWMAXIMIZED)` добавлен `UpdateWindow(h)` — окно рисует интерфейс до синхронного создания первого WebView (`native_paint` сократился с ~`308` мс до `32–35` мс).
- Добавлен асинхронный прогрев общего `ICoreWebView2Environment` (`start_env_warmup` → `Event::EnvReady` → `warm_env`) на стартовой странице без запуска лишних вкладок, с тем же каталогом `WebContext` и флагами `wry`. По замерам это экономит инициализацию среды (`warm_env_ms ≈ 37` мс), но основной процесс `msedgewebview2.exe` всё равно запускается только при первом `CreateCoreWebView2Controller` (`first_view_ms ≈ 229–251` мс против `260` мс без прогрева, а второй WebView создаётся за `53–60` мс). Скрытый пустой WebView не создавался ради экономии ОЗУ на стартовой странице.
- В `src/preconnect.rs`: реализован ограниченный DNS-прогрев `warm_dns_on_commit` (`ToSocketAddrs` в фоне с лимитом `32` хоста, паузой `60` с и фильтром `allowed`, без userinfo, raw IP и `localhost`), вызываемый только при явном коммите навигации в `create_view` параллельно с созданием WebView. Наведение на произвольные ссылки страниц и ввод в омнибоксе не вызывают сетевых запросов; HTML по `Range` не делится; штатный сетевой стек Chromium и общий `WebContext` сохранены. Добавлена пофазная трассировка `AVELLO_OPEN_TRACE`.

Сценарий и команды (PowerShell, корень проекта):

    cargo check --offline --tests
    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored
    python open_probe.py target/release/BeforePageOpen.exe 3   # и новой AvelloNative.exe
    python open_probe.py target/release/AvelloNative.exe --trace-two
    python open_probe.py target/release/BeforePageOpen.exe --start-tile   # и новой с --trace
    $env:PYTHONPATH = (Resolve-Path target/benchlib).Path; python benchmark.py Avello:5 Avello:5 Avello:5
    git diff --check

Результаты до и после (локальные тестовые страницы, новые временные профили):
- Холодный старт (1 вкладка, 3 прогона): `BeforePageOpen.exe` — `native_paint` `304–311` мс, первый `GET` `321,2` мс, DOM `335,9` мс, `FCP` `435,6` мс (внутр. `144` мс); новая `AvelloNative.exe` — `native_paint` **`32–35` мс**, `GET` `319,6` мс, DOM `337,9` мс, `FCP` `452,7` мс (внутр. `144` мс).
- Повторный старт (тот же профиль `WebView`, 3 прогона): `BeforePageOpen.exe` — `native_paint` `290–340` мс, `GET` `283,1` мс, DOM `300,2` мс, `FCP` `366,4` мс (`92` мс внутр.); новая `AvelloNative.exe` — `native_paint` **`33–34` мс**, `GET` `302,4` мс, DOM `320,2` мс, `FCP` `383,5` мс (`92` мс внутр.).
- Раздельно по фазам (`AVELLO_OPEN_TRACE` на 2 вкладках): холодный — `native_show=59,09` мс, 1-й `create_view=260,76` мс, 2-й `create_view=59,86` мс, `load_url=0,04` мс, `Busy=393,6` мс; повторный — `native_show=36,84` мс, 1-й `create_view=273,50` мс, 2-й `create_view=53,45` мс, `load_url=0,03` мс, `Busy=377,9` мс.
- Стартовая страница → клик по первому ярлыку (3 прогона, `warm_env`): `BeforePageOpen.exe` — `click_to_get` медиана `261,5` мс, `click_to_fcp` `379,2` мс; новая `AvelloNative.exe` — `warm_env_ms ≈ 37` мс (`warm_env_used=1`), `first_view_ms` `228,8–251,1` мс, `click_to_get` медиана **`258,3` мс**, `click_to_fcp` `388,9` мс.
- Пакет `benchmark.py Avello:5` (3 прогона, по 5 вкладок): по сравнению с исходной точкой `1.4.0` (медиана `1352` мс, `501,7` МиБ RSS, `473,0` МиБ private, `0,129%` CPU) текущая сборка показала `478 / 509 / 515` мс — медиана **`509` мс**, `479,8` МиБ RSS, `446,0` МиБ private, `0,0%` CPU после загрузки.
- Все **82** теста с `--include-ignored` прошли (`2.18s`), включая 2 новых теста `preconnect::tests`.

Ограничения. Эффект `warm_dns_on_commit` зависит от системного DNS-резолвера и кеша маршрутизатора/Windows (если включён собственный DoH в Chromium, DNS-запросы идут через него) и не замерялся на удалённых интернет-доменах. Стартовый прогрев `warm_env` не запускает фоновые процессы Chromium до первого `CreateCoreWebView2Controller`.

Следующее действие: этап 5 — аудит и оптимизация управления памятью и сна вкладок в `src/resources.rs`, `src/limits.rs` и `src/guard.js`.

## Этап 5 · 18 декабря 2026

Изменены `src/guard.js`, `src/policy.rs`, `src/limits.rs`, `src/resources.rs`, `src/web.rs`, `src/split.rs`, `src/main.rs` и `src/runtime_test.rs`. Сборка — `AvelloNative.exe` и `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `EB299A21E261F833A36CDCD9A3D897D3ACC6F67298C0393B31323819CFB84272` (контроль этапа 4 сохранён в `target/release/BeforeMemory.exe`, SHA-256 `52817B6358E34EE66031EF32E6F50430B45AACFF54383800180DC45D651608A9`).

Что изменено:
- В `src/policy.rs` и `src/limits.rs`: добавлена трёхуровневая классификация давления памяти `Pressure::{Normal, Elevated, Critical}` по `GlobalMemoryStatusEx` (`>=75%` или `<2 ГиБ` свободно → `Elevated`; `>=85%` или `<1 ГиБ` → `Critical`) и по доле JobObject-лимита `Budget::usage_ratio()` (`>=65%` → `Elevated`, `>=80%` → `Critical`). Для `Balanced` пороги сна/выгрузки адаптируются плавно (`300/1200` с → `120/300` с → `60/90` с), для `Eco` — (`60/75` с → `35/55` с → `20/35` с).
- В `src/guard.js`: помимо форм, `camera`/`microphone`, `pictureInPictureElement`, `audio/video` и `iframe/textarea/canvas`, добавлена защита активных потоков `getUserMedia` / `getDisplayMedia` (по `readyState === 'live'`), активных `RTCPeerConnection` (через `WeakRef` + `connectionstatechange`, без удержания закрытых объектов) и обработчиков `window.onbeforeunload`.
- В `src/resources.rs`, `src/web.rs`, `src/split.rs` и `src/main.rs`:
  - `manage()` сразу пропускает обход вкладок в режиме `Mode::Fast` (если не активен игровой режим), защищает загрузки на этапе range-пробы (`web::has_pending_downloads()`), не вызывает JS-пробу для вкладок со звуком (`t.audible || !t.silent()`) и сбрасывает `t.idle`, а при выгрузке или `Critical`-давлении при наличии спящих вкладок вызывает `trim_working_set()`.
  - `Event::Suspended` гарантирует перевод уснувшей вкладки в `MemoryUsageLevel::Low` (`t.memory_target(true)`).
  - Сбрасывается `t.idle = Instant::now()` при остановке звука (`Event::Audio` `audible: true → false`) и для обеих вкладок при выходе из split-режима (`split_action` / `activate`), чтобы они не усыплялись мгновенно сразу после разделения или окончания аудио.

Сценарий и команды (PowerShell, корень проекта):

    cargo check --offline --tests
    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored
    $env:PYTHONPATH = (Resolve-Path target/benchlib).Path; python benchmark.py Avello:5:65
    git diff --check

Результаты до и после:
- Тесты: `cargo check --offline --tests` без предупреждений; все **82** теста с `--include-ignored` прошли (`2.66s`), включая расширенный `policy::tests::adaptive` и живой `runtime_test::sleep_and_resume` (проверяющий защиту несохранённого `<input>`, активного `<video>`, `onbeforeunload`, `RTCPeerConnection`, а также сохранность `'saved'` и возврат `MemoryUsageTargetLevel == Normal` / `IsSuspended == false` после `wake()`).
- Простой 65 с с 5 локальными вкладками в режиме `Eco` (`benchmark.py Avello:5:65`):
  - `BeforeMemory.exe`: старт `paint_ms: 689`, `rss: 477,2`, `private: 447,7`, `processes: 11`; через 65 с — `timer_tabs: 1` (все 4 фоновые вкладки уснули), `rss: 501,7`, `private: 444,0`, `cpu: 0,0%`, `processes: 11`.
  - Новая `AvelloNative.exe`: старт `paint_ms: 487`, `rss: 480,8`, `private: 450,6`, `processes: 11`; через 65 с — `timer_tabs: 1` (все 4 фоновые уснули), `rss: 505,4`, `private: 449,3`, `cpu: 0,258%` (`processes: 10`).

Ограничения. Живые сценарии реального видеозвонка (`WebRTC`) и активной загрузки файла во время 65-секундного простоя проверялись через расширенный `runtime_test::sleep_and_resume` и аудит кода (`web::has_pending_downloads` / `t.audible` / `guard.js`), а не отдельным ручным прогоном в браузере; на тестовой машине при `benchmark.py` память оставалась в зоне `Pressure::Normal` (`<75%` загрузки, `>2` ГиБ свободно), поэтому пороги `Elevated`/`Critical` проверены юнит-тестами `policy::tests::adaptive`.

Следующее действие: этап 6 — аудит и объединение режимов экономии, баланса, максимальной/турбо производительности и игрового режима без дублирования.

## Этап 6 · 18 декабря 2026

Изменены `src/policy.rs`, `src/profile.rs`, `src/limits.rs`, `src/resources.rs`, `src/actions.rs`, `src/paint.rs` и `src/main.rs`. Сборка — `AvelloNative.exe` и `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `49E791C654E11E46FDCE3097CD0C37D923C40481FC1B17EA6674F05975B7493E` (контроль этапа 5 сохранён в `target/release/BeforeModes.exe`, SHA-256 `EB299A21E261F833A36CDCD9A3D897D3ACC6F67298C0393B31323819CFB84272`).

Что изменено:
- В `src/policy.rs`: `Mode` объединён в четыре явных профиля — **`Eco` («Экономия»)**, **`Balanced` («Баланс»)**, **`Fast` («Турбо», алиас serde `"Turbo"`)** и **`Gaming` («Игровой», агрессивный сон `20` с без принудительной выгрузки открытых вкладок)**; добавлен метод `Mode::saves_memory()`, единая `limits_for_mode(mode, pressure)`.
- В `src/resources.rs`, `src/main.rs` и `src/paint.rs`: введён `Browser::effective_mode()` (учитывает временную активацию `Gaming` при полноэкранной D3D-игре/свёрнутом окне поверх выбранного профиля и возвращает исходный профиль после выхода), убрано расхождение между раздельными проверками `prefs.saver` и `prefs.mode`.
- В `src/actions.rs` и `src/paint.rs`: дублирующий тумблер «Экономия памяти» убран; пункт «Профиль работы» (без сдвига внешних индексов `A::Option`) открывает выбор из 4 профилей и сброс; «Сброс режима» (`reset_performance_defaults` + `Prefs::reset_performance`) возвращает `Баланс`, интервал `5` мин, `Авто-игровой = Выкл.`, потоки загрузки `6`, авто-Гц и обнуляет лимиты CPU/RAM (с уведомлением о перезапуске, если JobObject-лимиты активны); «Авто-игровой» остался отдельным триггером автоопределения D3D-игр.
- В `src/profile.rs`: при загрузке `Prefs::migrate_mode()` мигрирует старые профили с `saver: false` в `Mode::Fast` («Турбо») и синхронизирует поля.

Сценарий и команды (PowerShell, корень проекта):

    cargo check --offline --tests
    cargo build --release --locked --offline
    cargo test --release --locked --offline -- --include-ignored
    python mode_probe.py target/release/AvelloNative.exe
    git diff --check

Результаты:
- Тесты: **83 passed; 0 failed** (`2.83s`), 0 предупреждений, включая новый `profile::tests::mode_migration_and_restart_roundtrip` (миграция `saver: false` → `Турбо`, загрузка `"Eco"`, `"Gaming"`, алиас `"Turbo"`, сброс всех полей до `Prefs::default()` и `runtime_test::sleep_and_resume`).
- Живой прогон в `AvelloNative.exe` (по 3 вкладки в новых временных профилях):
  - Профиль `Gaming` (`mode: "Gaming"`): через `24–27` с простоя активна осталась **1** из `3` вкладок (`active_timer_tabs: 1` — обе фоновые уснули).
  - Устаревший профиль `{"prefs":{"saver":false}}`: мигрирован в `Турбо` (`Fast`), через `25` с все **3** из `3` вкладок остались активными (`active_timer_tabs: 3`).

Ограничения. Автоматическое переключение по `QUNS_RUNNING_D3D_FULL_SCREEN` (`Авто-игровой`) в полноэкранной 3D-игре и перезапуск после изменения JobObject-лимитов `Процессоры`/`Лимит памяти` проверялись анализом кода, тестами `limits::job_roundtrip` и сериализацией `profile.json`, без запуска отдельной полноэкранной 3D-игры.

Следующее действие: этап 7 — аудит и тесты многопоточного загрузчика файлов в `src/downloads.rs` и `src/web.rs`.

## Этап 7 · 18 декабря 2026

Изменён `src/downloads.rs`. Сборка — `target/release/AvelloNative.exe`, версия `1.4.0`, SHA-256 `3D61CB05D330B67427888DFC23272B1C82AA261CA4C2A2F3D607355C97FA89ED`.

Что изменено:
- В `open_range_request` проверка границ `Content-Range` усилена: теперь `resp_start == start` и `resp_end == end` обязательны, а не просто `resp_end <= end`; ответ с неполным или смещённым диапазоном закрывается как ошибочная загрузка.
- Тест `multi_thread_range_download_and_sha256` переведён с 256 КБ на 2 МБ (минимум многопоточной загрузки), явно проверяет запуск именно с `4` потоками и вычисляет SHA-256 итогового файла.

Сценарий и команды (PowerShell, корень проекта):

    cargo build --release --locked --offline
    cargo test --release --locked --offline downloads::tests:: -- --nocapture
    cargo test --release --locked --offline downloads::tests::speed_1_vs_multi_thread_local_server -- --ignored --nocapture
    cargo test --release --locked --offline -- --include-ignored
    git diff --check

Результаты:
- Все тесты загрузчика без ignored: **8 passed, 0 failed**.
- Локальный замер 8 МБ: быстрый сервер — 1 поток `36,4` мс / `219,5` МБ/с, 6 потоков `35,7` мс / `224,1` МБ/с; сервер с задержкой 8 мс на 128 КБ — 1 поток `557,7` мс / `14,3` МБ/с, 6 потоков `98,1` мс / `81,6` МБ/с.
- Полный release-набор с ignored-тестами: **88 passed, 0 failed**.
- Существующие тесты подтверждают HTTP 206/Range, SHA-256 итогового файла, отмену и удаление `.avpart`, отказ при несовпадении границ или изменённом ETag, возврат probe к обычной загрузке при отсутствии Range, ограничение потоков `2–8`, удаление cookies при cross-origin redirect и отсутствие утечки cookie на CDN.

Ограничения. HTTP 206 и размеры проверены на локальном сервере, не на реальных CDN. Не проверены live-редиректы с реальными cookies, сервер с изменённым `Last-Modified` без смены ETag, сетевой обрыв и восстановление после паузы с повторным подключением. Для проверки скорости сохранялась бы контрольная сборка до пересборки; локального снимка перед этой правкой не было.

Следующее действие: этап 8 — итоговое сопоставление исходного и нового Avello, Chrome и Edge с фиксированными страницами и одинаковыми условиями.

## Этап 8 · 18 декабря 2026

Изменены `PERFORMANCE.md`, `CHANGELOG.md` и `PERFORMANCE_PROGRESS.ru.md`. Сборки — исходный Avello из коммита `8130484`, SHA-256 `90338127868D79422C4209FA9B5406032D9515F15C87BC3778BD8102A7F18B9A`; новая рабочая сборка — `target/release/AvelloNative.exe`, SHA-256 `3D61CB05D330B67427888DFC23272B1C82AA261CA4C2A2F3D607355C97FA89ED`.

Сценарий и команды:

    python benchmark.py Avello:5 Avello:5 Avello:5
    python benchmark.py Avello:30 Avello:30 Avello:30
    python benchmark.py Before:5 Before:5 Before:5
    python benchmark.py Before:30 Before:30 Before:30
    python benchmark.py Chrome:5 Chrome:5 Chrome:5
    python benchmark.py Edge:5 Edge:5 Edge:5
    python benchmark.py Chrome:30 Chrome:30 Chrome:30
    python benchmark.py Edge:30 Edge:30 Edge:30

Проверено по три прогона в каждой группе для 5 и 30 вкладок. Новая и исходная сборки получили временный профиль Avello с режимом Eco. Chrome и Edge получили временный профиль с отключением первых запусков и синхронизации. Все варианты открывали одинаковый локальный HTTP-сценарий с 300 карточками.

Результаты медиан:

| Вкладки | Вариант | FCP, мс | Рабочий набор, МиБ | Частная память, МиБ | CPU, % | Процессы |
|---:|---|---:|---:|---:|---:|---:|
| 5 | Avello до изменений | 683 | 482,2 | 465,6 | 0,065 | 11 |
| 5 | Avello новое | 486 | 480,0 | 446,7 | 0,000 | 11 |
| 5 | Chrome | недоступно как медиана (2789 в одном из трёх прогонов) | 821,2 | 424,1 | 0,451 | 13 |
| 5 | Edge | недоступно как медиана (6183 в одном из трёх прогонов) | 727,1 | 369,4 | 0,258 | 12 |
| 30 | Avello до изменений | 724 | 1440,4 | 2122,2 | 0,644 | 36 |
| 30 | Avello новое | 489 | 1447,7 | 2078,4 | 0,258 | 36 |
| 30 | Chrome | недоступно во всех трёх прогонах | 2061,2 | 1002,7 | 0,773 | 41 |
| 30 | Edge | недоступно во всех трёх прогонах | 1963,4 | 1022,8 | 0,578 | 40 |

Изменение нового Avello относительно исходного:
- 5 вкладок: FCP `683 → 486` мс (`-28,8%`), частная память `465,6 → 446,7` МиБ (`-4,1%`), рабочий набор `482,2 → 480,0` МиБ (`-0,5%`), CPU `0,065 → 0,000%`.
- 30 вкладок: FCP `724 → 489` мс (`-32,5%`), частная память `2122,2 → 2078,4` МиБ (`-2,1%`), рабочий набор `1440,4 → 1447,7` МиБ (`+0,5%`), CPU `0,644 → 0,258%` (`-59,9%`).

Ограничения. Chrome и Edge не дали подтверждённых событий FCP в большинстве прогонов; для 5 вкладок по одному значению для Chrome и Edge не образует медиану. Переключение вкладками клавишами, реальный YouTube/Pinterest, полноэкранная игра и сетевые cold-start сценарии отдельной UI-серией не проверены. Результаты не доказывают превосходство на реальном интернете.

Следующее действие отсутствует: основная очередь из восьми пунктов завершена. Для реальных интернет-сценариев необходим отдельный ручной прогон с тестовым профилем, не личным браузером.

## Avello 1.6.0 · этап 1: маршрутизация нативных страниц

Добавлен каркас точных внутренних маршрутов `avello://settings`, `history`, `downloads`, `bookmarks`, `extensions`, `passwords`, `performance`, `shield`, `profiles`, `updates`, `tabs` и `about`. Внутренние адреса обрабатываются приложением и не передаются WebView2; страницы можно открывать как вкладки из меню и адресной строки, а `Ctrl+,` открывает настройки. Восстановление вкладок принимает только известные точные маршруты; для восстановленной внутренней страницы заголовок берётся из таблицы страниц, а не из сохранённого профиля.

Настройки разделены по категориям и фильтруются по названию/значению через поле поиска. История, закладки, загрузки и остальные существующие нативные панели открываются на ширину вкладки. Добавлен отдельный экран «О браузере» и кнопка закрытия внутренней вкладки. Убраны кнопки/drag-grip старой боковой панели и её анимация; старые значения панели в профиле заменяются безопасными значениями по умолчанию, а генерация миниатюр отключена.

Проверки в рабочей копии:

    cargo check --offline --locked
    cargo test --offline --locked
    cargo build --release --offline --locked

Проверено: `cargo check` и release-сборка прошли; тесты — 87 passed, 0 failed, 5 ignored. Добавлены тесты восстановления `avello://settings` без WebView, отказа изменённого маршрута с query-параметром и сброса старых настроек боковой панели без изменения других параметров. Это завершает только этап маршрутизации и базового каркаса, не весь редизайн 1.6.0.

Ограничения и следующее действие: в коде остаётся часть устаревших dock/preview state и таймерных обработчиков; полное удаление этого модуля ещё не выполнено. Визуальный UI-прогон, ручная проверка навигации/поиска и замер памяти после переработки не проводились. Следующий этап — удалить оставшийся код dock/preview, затем проверить все внутренние страницы и профили на Windows.

## Avello 1.6.0 · этап 2: удаление боковой панели

Удалены модуль `src/dock.rs`, хранение настроек dock в `Prefs`, перетаскивание и изменение ширины старой панели, обработчики её таймеров, анимация открытия, окно предпросмотра и создание снимков вкладок. Геометрия перенесена в `src/layout.rs`: веб-сайты занимают рабочую область целиком, настройки используют левую навигацию, остальные внутренние страницы — полную ширину. Неизвестный ключ `dock` в старых JSON-профилях игнорируется serde, прочие параметры и восстановление вкладок сохраняются; при следующем сохранении удалённый ключ не записывается.

README обновлён для новых внутренних страниц и сочетаний клавиш. Проверки после удаления:

    rustfmt --check --edition 2021 --config skip_children=true <изменённые Rust-файлы>
    cargo test --offline --locked
    cargo build --release --offline --locked
    git diff --check

Результат: форматирование, тесты (86 passed, 0 failed, 5 ignored), release-сборка и проверка diff прошли. Добавлен тест геометрии, подтверждающий полную ширину внутренних страниц и отдельное место под навигацию только в настройках. Отдельно запущен игнорируемый runtime-тест `runtime_test::sleep_and_resume`: 1 passed; его измерения не являются сравнительным замером памяти редизайна.

Ограничения и следующее действие: интерактивный запуск приложения, проверка страниц мышью/клавиатурой и замер памяти пока не выполнялись. Следующий этап — UI-прогон всех `avello://` маршрутов, категорий и поиска в тестовом профиле; затем измерить память после удаления снимков и WebView2 для внутренних страниц.

## Avello 1.6.0 · этап 3: проверка и замер памяти

Сравнил release-сборку до редизайна (`Before`, исходники текущего `HEAD`) и новую рабочую сборку (`Avello`) существующим `benchmark.py`: по три чередующихся прогона, пять вкладок, одинаковые временные профили и локальная страница с 300 карточками. Во всех шести прогонах загружены 5 из 5 вкладок; для каждой получено событие FCP.

Медианы трёх прогонов:

| Показатель | До редизайна | Новая сборка | Изменение |
|---|---:|---:|---:|
| Рабочий набор, МиБ | 482,1 | 474,4 | −7,7 МиБ (−1,6%) |
| Частная память, МиБ | 487,7 | 484,8 | −2,9 МиБ (−0,6%) |
| FCP, мс | 612 | 516 | −96 мс (−15,7%) |

Три прогона дают только ориентир, а не доказательство устойчивого выигрыша: разброс частной памяти внутри исходной серии — 15,2 МиБ, поэтому изменение медианы на 2,9 МиБ нельзя считать значимым снижением памяти. Замер касается пяти обычных веб-вкладок, а не отдельной нативной страницы; экономию памяти от внутренних страниц он не измеряет.

Повторно прошли `cargo test --offline --locked` (86 passed, 0 failed, 5 ignored), проверка форматирования изменённых Rust-файлов с `skip_children=true`, `cargo build --release --offline --locked` и `git diff --check`. Тесты подтверждают внутренние маршруты, поиск/категории настроек, полную ширину страниц и восстановление внутренних вкладок.

Ограничение UI-проверки: приложение удалось открыть в гостевом режиме, но инструмент доступности увидел только поле адреса, а снимок окна получить не удалось. Поэтому переходы мышью/клавиатурой и визуальную компоновку вручную подтвердить не получилось; автоматические тесты прошли. Следующее действие — ручной визуальный прогон внутренних страниц в среде с доступным захватом окна. Версию проекта и публикацию не менял.
