# AuriSteg

AuriSteg — стеганографический инструмент для сокрытия сообщений в изображениях. Использует адаптивное распределение данных по шумным участкам изображения с контролем статистических искажений.

## Спецификация

- **Модифицируемые биты:** R:LSB, G:LSB, B:LSB+bit1 (3 бита на пиксель)
- **Бюджет:** пиксели с достаточной локальной дисперсией (anti-aliased края, текстуры, сенсорный шум)
- **Траектория:** детерминистический псевдослучайный обходных пикселей на основе пароля
- **Разреженная встройка:** данные распределяются с адаптивным шагом (spacing 1–31) для минимизации видимых артефактов
- **Защита:** AES-256-GCM шифрование + padded до uniform длины
- **Fluff:** Post-встройка случайного шума в неиспользованные шумные пиксели для маскировки

## Установка

```bash
git clone https://github.com/muwrec/auristeg
cd auristeg
cargo build --release
```

> **Примечание:** при сборке всей программы целиком (`cargo build --release`) будет собран и CLI, и GUI. Чтобы собрать только CLI: `cargo build --release -p auristeg-cli`; только GUI: `cargo build --release -p auristeg-gui`.

## Использование

### CLI

```bash
# Встроить сообщение
cargo run --release --bin auristeg-cli -- embed input.jpg output.png "password" -m "secret message"

# Встроить из файла
cargo run --release --bin auristeg-cli -- embed input.jpg output.png "password" -f message.txt

# Извлечь сообщение
cargo run --release --bin auristeg-cli -- extract image.png "password"

# Показать вместимость изображения
cargo run --release --bin auristeg-cli -- info image.png
```

### GUI (визуализатор битовых плоскостей)

```bash
cargo run --release --bin auristeg-gui
```

GUI позволяет просматривать оригинал и отдельные битовые плоскости (R/G/B, LSB-0 … LSB-7) с зумом и панорамированием.

## Примеры

В директории `examples/` находятся тестовые изображения с встроенными сообщениями:

```
examples/
├── info.md              # пароль и сообщение
├── meme_stego.png
├── photo_1_stego.png
├── photo_2_stego.png
└── ui_stego.png
```

```bash
# Извлечь сообщение из примера
cargo run --release --bin auristeg-cli -- extract examples/meme_stego.png "stwong_passwowd:3"
```

## Известная проблема

На UI-скриншотах и изображениях с большими однородными областями (например, скриншоты интерфейсов) алгоритму сложно найти достаточное количество шумных пикселей для встройки. Из-за нехватки бюджета данные могут попадать в «пустые» однородные регионы, что делает стеганографию обнаружимой. Рекомендуется использовать фотографии с насыщенной текстурой (природные снимки, городские пейзажи).

## Проект

Проект разделён на три крейта:

- **`auristeg-core`** — библиотека: crypto, stego, budget, trajectory, metadata
- **`auristeg-cli`** — консольный интерфейс
- **`auristeg-gui`** — десктопный GUI на egui/eframe
