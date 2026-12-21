<div align="center">

<a id="top"></a>

# 🧩 SDK Lattice

### Единый прикладной фасад сетевого стека Lattice

[![CI](https://github.com/F000NKKK/sdk-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/sdk-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![MSRV](https://img.shields.io/badge/MSRV-1.100-lightgrey.svg)](Cargo.toml)

🇺🇸 [English](README.md) | 🇷🇺 **Русский**

[Архитектура](ARCHITECTURE.md) • [Исходники](crates/) • [Разработка](#-разработка)

</div>

---

Опубликованные зависимости workspace: Mem Materia 0.5.0, Async Lattice 0.5.0,
Cap Potentia Core 0.1.0 и Link Lattice 0.1.0 из crates.io.
Остальные компоненты закреплены на согласованных Git-ревизиях.
Link предоставляет кодеки кадров и модели; ввод-вывод туннельных устройств относится к Tunnel Lattice.

## 📖 Обзор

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

Для нескольких рабочих потоков включите `native-async` и создайте
`sdk_lattice::runtime::native::ThreadPool`. С фичей `transport-native`
передайте реактор выбранного потока в провайдер и запускайте связанные
сокетные задачи через дескриптор того же потока.

| Фича | Что подключает |
| --- | --- |
| `runtime` | Переносимые асинхронные примитивы и трейты ввода-вывода |
| `runtime-test-support` | Вспомогательные средства Async Lattice для тестов |
| `native-async` | Нативный реактор и пул потоков Async Lattice для Linux, Windows и macOS |
| `transport` | Типы транспорта, кодеки и трейты провайдеров |
| `transport-native` | Нативный провайдер Transport Lattice для выбранной ОС |
| `http` | HTTP-модели и контракты без протокольного движка |
| `http1` | Явный HTTP/1.1-бэкенд открывает API `http` |
| `http2` | HTTP/2-клиент для одиночных запросов, кадры, управление потоком и HPACK |
| `http2-server` | Сервер HTTP/2: один обмен на принятом соединении |
| `http3-wire` | Кадры HTTP/3, начальные SETTINGS и статический QPACK без открытия фасада QUIC |
| `http3` | Клиент HTTP/3 на один запрос; провайдер QUIC передаётся явно, фасад QUIC не открывается. |
| `http-hpack` | Кодеки HPACK отдельно, без включения HTTP/2 |
| `tls` | Контракты рукопожатия и сессии без TLS-бэкенда |
| `tls-ring` / `tls-aws-lc` | Явный выбор криптопровайдера Rustls |
| `https` | HTTP/1.1 поверх явно переданного TLS-провайдера |
| `https-tls-ring` / `https-tls-aws-lc` | Конструкторы HTTPS с явным доверием, без открытия TLS API |
| `net` | Инспекция, настройка и синхронный мониторинг сети ОС |
| `net-async` | Асинхронный мониторинг Net Lattice; включает `net` |
| `tunnel` | Модели и контракты туннелей без бэкенда |
| `tunnel-pmtu` | Path MTU на явно выбранном пути приёма и отправки IP-пакетов |
| `tunnel-ndp` | Обновление IPv6-соседей и маршрутов на выбранном Ethernet/VLAN-входе |
| `dns` | Модели DNS и контракты резолвера и сервера без выбора рантайма |
| `dns-lattice-transport` / `dns-native-transport` | Общий и нативный провайдеры Transport Lattice |
| `dns-lattice-tls` | DNS через переданное приложением рукопожатие TLS Lattice |
| `dns-lattice-http` | DNS-over-HTTPS POST через общий клиент HTTP Lattice, без Tokio |
| `dns-lattice-http2` | Клиент и сервер DoH/2 (GET и POST) с обязательным ALPN h2, без открытия фасада HTTP; у сервера есть явный последовательный режим с лимитом ответов и общим сроком |
| `dns-lattice-http3` | Клиентский адаптер DoH/3 GET и POST через переданный приложением QUIC endpoint, без открытия фасадов HTTP и QUIC |
| `dns-lattice-doq` | DNS поверх переданного приложением QUIC-провайдера; фасад QUIC не открывается |
| `dnssec-sha2` / `dnssec-ring` / `dnssec-validation` | Отдельные возможности DNSSEC |
| `flow` | Компиляция политик и неизменяемые снимки правил без изменений ОС |
| `link` | Представления Ethernet-кадров и типы канального уровня |
| `ip` | Представления пакетов IPv4/IPv6 и типы адресов |
| `quic` | Идентификаторы, разбор заголовков и кадров, контракты QUIC без движка |
| `quic-tls-ring`, `quic-tls-aws-lc` | Защита пакетов QUIC через Ring или AWS-LC, без открытия фасада TLS |

Для ограниченного пула UDP создайте `memory::native::SlabPool` с фичей `memory-native` и передайте его в `protocols::dns::upstream::DatagramBackend::with_buffer_pool`. Один буфер используется для отправки, приёма и повтора без EDNS и возвращается до перехода на TCP. Если свободных буферов нет, сокет не открывается.

Нативный DoH различает ошибки сертификата или имени узла и сбои транспорта. Открывать публичные модули HTTP и рантайма не нужно.

Фича `http` добавляет Async, Transport, IP и Link Lattice в зависимости,
но не открывает их модули в SDK. Для прямого доступа укажите
`runtime`, `transport`, `ip` или `link`. Аналогично `https` использует
TLS внутри, а доступ к его API включается фичей `tls` или фичей провайдера.

Для `https` приложение передаёт бэкенд с проверкой имени сервера и
доверенных сертификатов. SDK не выбирает бэкенд и не переключается
на незашифрованный HTTP при ошибке рукопожатия.

По умолчанию ничего не включено. Фичи `linux`, `windows` и `macos`
выбирают нативные бэкенды только для подключённых компонентов и не открывают
их модули в SDK. Для нативного DNS достаточно `dns-lattice-transport`
и фичи своей платформы. Для DNS поверх TLS укажите провайдер явно:
`dns-lattice-tls-ring` или `dns-lattice-tls-aws-lc`.

SDK не подключает Tokio, async-io или другие внешние асинхронные рантаймы.
Он не открывает соединения, не запускает фоновые задачи и не меняет
сетевые настройки при включении фич. Для туннелей доступны нативные Linux
TUN/TAP, macOS utun и feth/BPF, а на Windows — Wintun TUN с явно
переданным абсолютным путём к доверенной DLL. Windows TAP пока нет.
С `dns-lattice-doq` приложение передаёт QUIC-провайдер с проверкой
подлинности по TLS 1.3, ALPN `doq` и отключёнными ранними данными.
Фасад `protocols::dns` открывает `LatticeDoqBackend`,
`resolve_lattice_doq_on_connection` и серверный метод
`RequestHandler::serve_lattice_doq_exchange`. Для доступа к фасаду QUIC
укажите `quic` отдельно. Нативного эндпоинта и пула соединений в этом
профиле нет; нативным DoQ и DoH/3 ещё нужен движок QUIC.

## Интеграция пакетов и политик

С фичами `ip,transport` интерфейс `network::packet::PacketRef` разбирает IP и TCP/UDP без копирования нагрузки. `link` добавляет Ethernet/VLAN, `flow` — адаптацию метаданных для политик. `policy::flow_from_ip` и `policy::evaluate_ip` требуют `ip,flow`, без обязательного разбора транспорта. Проверка контрольных сумм и сборка фрагментов не входят в этот контракт. С фичами `memory-aligned-pool,transport-native` нативный UDP принимает пакет сразу в буфер из ограниченного пула Materia через `UdpSocket::recv_from_owned`. Пул включается явно; принимать пакеты в собственный переиспользуемый буфер по-прежнему можно.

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

## 🛠️ Разработка

```sh
cargo check --workspace
cargo test --workspace
```

Матрица поддерживаемых фич описана в архитектуре и CI репозитория.
