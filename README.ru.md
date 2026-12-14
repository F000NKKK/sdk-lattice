# SDK Lattice

Одна зависимость SDK открывает Async, Transport, TLS, HTTP, Net, Tunnel,
DNS, Flow, Link, IP и QUIC Lattice.
Для сборки нужен Rust 1.100 или новее.

### Разделы SDK

- `protocols`: HTTP, DNS, TLS и QUIC.
- `network`: Link, IP, Transport, Net и Tunnel.
- `runtime`: асинхронный ввод-вывод и выполнение задач.
- `policy::flow`: сетевые политики.

С `features = ["http"]` доступен `sdk_lattice::protocols::http`;
модули нижних уровней остаются закрыты.

| Фича | Что подключает |
| --- | --- |
| `runtime` | Переносимые асинхронные примитивы и трейты ввода-вывода |
| `runtime-test-support` | Вспомогательные средства Async Lattice для тестов |
| `native-async` | Нативный реактор закреплённой версии Async Lattice (Linux) |
| `transport` | Типы транспорта, кодеки и трейты провайдеров |
| `transport-native` | Нативный провайдер Transport Lattice (Linux в закреплённой версии) |
| `http` | HTTP-модели и контракты без протокольного движка |
| `http1` | Явный HTTP/1.1-бэкенд открывает API `http` |
| `http2` | Кадры HTTP/2, настройки, управление потоком, состояние потоков и HPACK (без сетевого клиента HTTP/2) |
| `http-hpack` | Кодеки HPACK отдельно, без включения HTTP/2 |
| `tls` | Контракты рукопожатия и сессии без TLS-бэкенда |
| `tls-ring` / `tls-aws-lc` | Явный выбор криптопровайдера Rustls |
| `https` | HTTP/1.1 поверх явно переданного TLS-провайдера |
| `https-tls-ring` / `https-tls-aws-lc` | Конструкторы HTTPS с явным доверием, без открытия TLS API |
| `net` | Инспекция, настройка и синхронный мониторинг сети ОС |
| `net-async` | Асинхронный мониторинг Net Lattice; включает `net` |
| `tunnel` | Модели и контракты туннелей без бэкенда |
| `tunnel-tun-rs` | Бэкенд tun-rs, синхронный без опции рантайма |
| `tunnel-async-io` / `tunnel-tokio` | Явные опции совместимости с рантаймами |
| `dns` | Модели DNS и контракты резолвера и сервера без выбора рантайма |
| `dns-lattice-transport` / `dns-native-transport` | Общий и нативный провайдеры Transport Lattice |
| `dns-lattice-tls` | DNS через переданное приложением рукопожатие TLS Lattice |
| `dns-lattice-http` | DNS-over-HTTPS POST через общий клиент HTTP Lattice, без Tokio |
| `dnssec-sha2` / `dnssec-ring` / `dnssec-validation` | Отдельные возможности DNSSEC |
| `flow` | Компиляция политик и неизменяемые снимки правил без изменений ОС |
| `link` | Представления Ethernet-кадров и типы канального уровня |
| `ip` | Представления пакетов IPv4/IPv6 и типы адресов |
| `quic` | Идентификаторы, разбор заголовков и кадров, контракты QUIC без движка |

Фича `http` добавляет Async, Transport, IP и Link Lattice в зависимости,
но не открывает их модули в SDK. Для прямого доступа укажите
`runtime`, `transport`, `ip` или `link`. Аналогично `https` использует
TLS внутри, а доступ к его API включается фичей `tls` или фичей провайдера.

Для `https` приложение передаёт бэкенд с проверкой имени сервера и
доверенных сертификатов. SDK не выбирает бэкенд и не переключается
на незашифрованный HTTP при ошибке рукопожатия.

По умолчанию ничего не включено. SDK переэкспортирует исходные типы и не
запускает фоновые задачи. HTTP/1.1 использует собственный кодек HTTP
Lattice. Этому пути не нужны Hyper, Tokio или async-io; режимы
совместимости ниже могут подключать свой рантайм. Нативный рантайм
не означает, что на каждой ОС уже есть нативный TCP-провайдер. Опции
Net сами не открывают соединения и не меняют настройки ОС.

При использовании tun-rs выбирайте не больше одного рантайма для
туннелей. Не используйте `--all-features`: он включит оба. Закреплённая
ревизия Tunnel Lattice ещё не предоставляет новый нативный бэкенд поверх
Async Lattice. Опция `tunnel` не включает рантайм совместимости.

Режимы совместимости `dns-tokio`, `dns-async-io`, `dns-tls-stream`,
`dns-dot`, `dns-doh` и `dns-doq` включаются явно. Для старых бэкендов
DoT/DoH/DoQ укажите `dns-tls-ring` или `dns-tls-aws-lc`. Для общего
транспорта TLS Lattice его необязательный бэкенд Rustls доступен через
`dns-lattice-tls-ring` или `dns-lattice-tls-aws-lc`. В закреплённой версии
нативный транспорт DNS реализован на Linux.

## Экосистема Lattice

Net Lattice и DNS Lattice выпустили стабильные версии 1.x; Tunnel Lattice
опубликован в версии до 1.0. Flow Lattice остаётся на стадии инициализации, фасад SDK экспериментальный. Актуальный статус указан в репозитории каждого проекта.

| Крейт | Назначение |
| --- | --- |
| [net-lattice](https://github.com/F000NKKK/net-lattice) | Инспекция и настройка сетевого стека ОС (маршруты, DNS, интерфейсы) |
| [tunnel-lattice](https://github.com/F000NKKK/tunnel-lattice) | TUN/TAP туннельные интерфейсы |
| [dns-lattice](https://github.com/F000NKKK/dns-lattice) | Программируемый DNS control plane |
| [flow-lattice](https://github.com/F000NKKK/flow-lattice) | Компилятор политик: правила -> платформенно-нейтральные сетевые планы |
| [sdk-lattice](https://github.com/F000NKKK/sdk-lattice) | Прикладной SDK, объединяющий крейты выше |

## Участие в разработке

См. [CONTRIBUTING.md](CONTRIBUTING.md). На этой стадии наиболее ценна обратная
связь по объёму и направлению API.

## Лицензия

Распространяется под [Mozilla Public License 2.0](LICENSE).

[Все фичи, расширения и бэкенды](FEATURES.md).
