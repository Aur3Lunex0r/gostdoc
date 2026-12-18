---
preset: lab
work: ЛАБОРАТОРНАЯ РАБОТА № 1
title: Нормализация реляционной базы данных и анализ планов выполнения запросов в PostgreSQL
discipline: Базы данных
student: Соколов А. Д.
group: РИ-341003
teacher: Смирнов К. В.
city: Екатеринбург
year: 2026
toc: true
data: metrics.json
tags:
  - lab
  - postgresql
  - databases
aliases:
  - Лабораторная 1 БД
cssclasses:
  - gost-report
---

%% Черновая заметка Obsidian: проверить индексы на 500 000 строках перед защитой %%

# ВВЕДЕНИЕ

Целью настоящей лабораторной работы является освоение методов нормализации реляционных схем данных до третьей нормальной формы (3НФ), наполнение таблиц тестовыми массивами значительного объёма и исследование влияния индексов типа B-Tree на время выполнения SQL-запросов с помощью инструмента `EXPLAIN ANALYZE` в СУБД PostgreSQL [@pg16].

%%
Многострочный комментарий Obsidian.
Этот блок должен полностью отсутствовать в итоговом PDF.
%%

Для достижения поставленной цели решены следующие задачи:
- проведена декомпозиция исходной ненормализованной таблицы заказов интернет-магазина в схему, удовлетворяющую требованиям 3НФ;
- сгенерирован тестовый набор из {{clients_count}} записей клиентов и {{orders_count}} записей заказов функцией `generate_series()`;
- выполнены замеры времени выполнения запросов без индексов, с одиночным индексом и с составным покрывающим индексом;
- проанализированы планы соединений таблиц (`Nested Loop`, `Hash Join`) и даны практические рекомендации по индексированию.

# 1 Проектирование и нормализация схемы данных

Исходная ненормализованная таблица `raw_orders_flat` содержала повторяющиеся группы товаров и транзитивные зависимости между идентификатором заказа, реквизитами клиента и атрибутами товара. Подобная организация данных порождает аномалии вставки, обновления и удаления [@date_db].

В результате приведения к 3НФ выделены четыре связанные сущности: `clients`, `products`, `orders` и `order_items`. Характеристика спроектированных таблиц приведена в таблице @tbl:schema:

: Структура нормализованной базы данных интернет-магазина {#tbl:schema}
| Таблица | Первичный ключ | Внешние ключи и ограничения | Назначение сущности |
| --- | --- | --- | --- |
| `clients` | `id (SERIAL)` | `email UNIQUE NOT NULL` | Учётные карточки покупателей и контактные данные |
| `products` | `id (SERIAL)` | `price >= 0`, `stock >= 0` | Каталог товарных позиций и складские остатки |
| `orders` | `id (SERIAL)` | `client_id -> clients(id)`<br>`ON DELETE CASCADE` | Заголовки заказов, дата оформления и текущий статус |
| `order_items` | `(order_id, product_id)` | `order_id -> orders(id)`<br>`product_id -> products(id)` | Позиции заказов с контролем `quantity > 0` |

Листинг 1 – SQL-скрипт создания нормализованной схемы данных {#lst:ddl}
```sql
CREATE TABLE clients (
    id         SERIAL PRIMARY KEY,
    full_name  VARCHAR(150) NOT NULL,
    email      VARCHAR(100) UNIQUE NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE products (
    id    SERIAL PRIMARY KEY,
    title VARCHAR(200) NOT NULL,
    price NUMERIC(10, 2) NOT NULL CHECK (price >= 0),
    stock INT NOT NULL DEFAULT 0 CHECK (stock >= 0)
);

CREATE TABLE orders (
    id         SERIAL PRIMARY KEY,
    client_id  INT NOT NULL REFERENCES clients(id) ON DELETE CASCADE,
    order_date TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    status     VARCHAR(30) NOT NULL
);

CREATE TABLE order_items (
    order_id   INT NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    product_id INT NOT NULL REFERENCES products(id),
    quantity   INT NOT NULL CHECK (quantity > 0),
    PRIMARY KEY (order_id, product_id)
);
```

Наполнение базы данных выполнялось встроенным генератором рядов `generate_series` без внешних скриптов. В таблицу `clients` загружено {{clients_count}} строк, в таблицу `orders` – {{orders_count}} строк с равномерным распределением по четырём статусам (`pending`, `paid`, `shipped`, `cancelled`) и случайной датой в пределах последних 365 суток.

> [!note] Обновление статистики планировщика
> После массовой загрузки данных и создания индексов обязательно выполняется команда `ANALYZE orders;`, обновляющая гистограммы распределения значений в системном каталоге `pg_statistic`. Без актуальной статистики оптимизатор способен выбрать неэффективный план `Seq Scan`.

# 2 Исследование планов выполнения и влияния индексов

## 2.1 Методика замеров EXPLAIN ANALYZE

Для объективной оценки производительности каждый контрольный запрос выполнялся по пять раз после прогрева буферного кэша `shared_buffers`, фиксировалось медианное значение `Execution Time`. Для запросов, изменяющих данные, использовалась обёртка `BEGIN; EXPLAIN ANALYZE ...; ROLLBACK;`.

> [!warning] Различие между стоимостью и временем
> Показатель `cost` в выводе `EXPLAIN` измеряется в условных единицах стоимости дискового и процессорного ввода-вывода, а не в миллисекундах. Реальное время исполнения отображается только при добавлении опции `ANALYZE`.

## 2.2 Сравнение планов сканирования и соединений

Замеры проводились на пяти объёмах таблицы `orders` (от 50 000 до 1 000 000 строк) для выборки последних заказов конкретного клиента за последние 30 дней и фильтрации по статусу. Результаты профилирования для базового объёма {{orders_count}} строк систематизированы в таблице @tbl:bench:

: Сравнение планов выполнения запросов на 500 000 записях таблицы orders {#tbl:bench}
| Сценарий запроса | Используемый индекс | Выбранный узел плана | Оценка cost | Время, мс | Ускорение |
| --- | --- | --- | --- | --- | --- |
| Фильтр по `client_id` и дате | Отсутствует | `Parallel Seq Scan` | 11 482 | {{seq_scan_ms:.2f}} | 1,0 |
| Фильтр по `client_id` | `idx_orders_client_id` | `Bitmap Heap Scan` | 38,4 | 1,94 | 105,3 |
| Фильтр по `status = 'paid'` (селективность 25 %) | `idx_orders_status` | `Bitmap Index Scan` | 4 210 | 48,15 | 4,2 |
| Фильтр по `client_id` и `order_date` | `idx_orders_client_date` | `Index Scan` | 14,2 | {{btree_scan_ms:.2f}} | 229,6 |
| Покрывающий запрос (`client_id`, `order_date`, `status`) | `idx_orders_cover` (`INCLUDE`) | `Index Only Scan` | 8,6 | {{composite_scan_ms:.2f}} | {{speedup_factor:.1f}} |
| Соединение `clients JOIN orders` по `email` | `clients_email_key` + `idx_orders_client_date` | `Nested Loop` | 19,8 | 0,62 | 329,5 |
| Агрегация выручки по всем статусам | Отсутствует | `HashAggregate` + `Seq Scan` | 12 910 | 189,40 | 1,0 |
| Поиск заказов за последний час (селективность 0,01 %) | `idx_orders_order_date` | `Index Scan Backward` | 21,5 | 0,54 | 378,4 |
| Проверка дубликатов `email` | `clients_email_key` | `Index Only Scan` | 4,4 | 0,11 | 1 857,5 |
| Частичный индекс для `status = 'pending'` | `idx_orders_pending_partial` | `Index Scan` | 185,0 | 1,42 | 143,9 |

Примечание – Все измерения выполнены на локальном экземпляре PostgreSQL 16.2 при `shared_buffers = 256MB` и `work_mem = 16MB`.

График зависимости времени выполнения запроса от размера таблицы в логарифмическом масштабе представлен на рисунке @fig:perf.

![[index_perf.png|Зависимость времени выполнения запроса от объёма таблицы orders|14.5cm]] {#fig:perf}

Как видно из рисунка @fig:perf и таблицы @tbl:bench, время последовательного сканирования `Seq Scan` растёт линейно пропорционально числу страниц таблицы (до 428,7 мс на 1 000 000 строк), тогда как время поиска по составному индексу B-Tree изменяется логарифмически (от 0,21 мс до 0,44 мс). На объёме {{orders_count}} строк применение покрывающего составного индекса обеспечило ускорение в {{speedup_factor:.1f}} раза – с {{seq_scan_ms:.2f}} мс до {{composite_scan_ms:.2f}} мс.

В то же время при низкой селективности условия (`status = 'paid'`, около 25 % строк таблицы) планировщик справедливо отказывается от обычного `Index Scan` в пользу `Bitmap Index Scan` или `Seq Scan`, поскольку случайный доступ к четверти страниц кучи обходится дороже последовательного чтения. При соединении `clients` и `orders` с фильтрацией по уникальному `email` оптимизатор переходит от `Hash Join` к `Nested Loop`, обращаясь к индексу внешнего ключа за доли миллисекунды. Полный листинг команд создания индексов и вывода `EXPLAIN ANALYZE` вынесен в приложение @app:sql.

# ЗАКЛЮЧЕНИЕ

В ходе лабораторной работы спроектирована реляционная схема интернет-магазина в третьей нормальной форме, сгенерирован тестовый массив объёмом {{orders_count}} заказов и исследовано влияние различных стратегий индексирования PostgreSQL. Экспериментально подтверждено, что создание составного покрывающего B-Tree индекса по `(client_id, order_date) INCLUDE (status)` сокращает время отклика в {{speedup_factor:.1f}} раза за счёт перехода от `Seq Scan` к `Index Only Scan`. Показано также, что выбор оптимального плана зависит от селективности предиката и актуальности статистики `ANALYZE`.

# СПИСОК ИСПОЛЬЗОВАННЫХ ИСТОЧНИКОВ

:::bib
@pg16: PostgreSQL 16.2 Documentation. Chapter 11: Indexes; Chapter 14: Performance Tips [Электронный ресурс]. URL: https://www.postgresql.org/docs/16/ (дата обращения: 12.10.2026).
@date_db: Дейт К. Дж. Введение в системы баз данных : пер. с англ. 8-е изд. М. : Вильямс, 2005. 1328 с.
@rogov_pg: Рогов Е. В. PostgreSQL изнутри. М. : ДМК Пресс, 2023. 660 с.
:::

:::appendix А (справочное) Скрипт создания индексов и пример вывода EXPLAIN ANALYZE {#app:sql}

Листинг А.1 – Создание составного и покрывающего индексов и профилирование {#lst:app_idx}
```sql
CREATE INDEX idx_orders_client_date
    ON orders (client_id, order_date DESC);
CREATE INDEX idx_orders_cover
    ON orders (client_id, order_date DESC) INCLUDE (status);
ANALYZE orders;
EXPLAIN (ANALYZE, BUFFERS)
SELECT order_date, status
FROM orders
WHERE client_id = 12345
  AND order_date >= NOW() - INTERVAL '30 days';
-- Index Only Scan using idx_orders_cover on orders
--   Index Cond: ((client_id = 12345) AND (order_date >= ...))
--   Heap Fetches: 0
--   Execution Time: 0.362 ms
```

:::
