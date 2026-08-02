import sqlite3
import os

def create_chinook_db(db_path):
    os.makedirs(os.path.dirname(db_path), exist_ok=True)
    conn = sqlite3.connect(db_path)
    c = conn.cursor()

    c.execute('CREATE TABLE IF NOT EXISTS artists (artist_id INTEGER PRIMARY KEY, name TEXT)')
    c.executemany('INSERT OR IGNORE INTO artists VALUES (?, ?)', [
        (1, 'AC/DC'), (2, 'Accept'), (3, 'Aerosmith'), (4, 'Alanis Morissette'),
        (5, 'Alice In Chains'), (6, 'Antônio Carlos Jobim'), (7, 'Apocalyptica'), (8, 'Audioslave'),
        (9, 'BackBeat'), (10, 'Billy Cobham'), (11, 'Black Sabbath'), (12, 'Deep Purple')
    ])

    c.execute('CREATE TABLE IF NOT EXISTS albums (album_id INTEGER PRIMARY KEY, title TEXT, artist_id INTEGER)')
    c.executemany('INSERT OR IGNORE INTO albums VALUES (?, ?, ?)', [
        (1, 'For Those About To Rock We Salute You', 1),
        (2, 'Balls to the Wall', 2),
        (3, 'Restless and Wild', 2),
        (4, 'Let There Be Rock', 1),
        (5, 'Jagged Little Pill', 4),
        (6, 'Facelift', 5),
        (7, 'Warner 25 Anos', 6),
        (8, 'Plays Metallica By Four Cellos', 7),
        (9, 'Audioslave', 8),
        (10, 'Out Of Exile', 8)
    ])

    c.execute('CREATE TABLE IF NOT EXISTS tracks (track_id INTEGER PRIMARY KEY, name TEXT, album_id INTEGER, media_type TEXT, genre TEXT, composer TEXT, milliseconds INTEGER, unit_price REAL)')
    c.executemany('INSERT OR IGNORE INTO tracks VALUES (?, ?, ?, ?, ?, ?, ?, ?)', [
        (1, 'For Those About To Rock (We Salute You)', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 343719, 0.99),
        (2, 'Balls to the Wall', 2, 'Protected AAC audio file', 'Rock', 'Accept', 342562, 0.99),
        (3, 'Fast As a Shark', 3, 'Protected AAC audio file', 'Metal', 'F. Baltes, S. Kaufmann, U. Dirkschneider, W. Hoffmann', 230619, 0.99),
        (4, 'Restless and Wild', 3, 'Protected AAC audio file', 'Metal', 'F. Baltes, R.A. Smith-Diesel, S. Kaufmann, U. Dirkschneider, W. Hoffmann', 252051, 0.99),
        (5, 'Princess of the Dawn', 3, 'Protected AAC audio file', 'Metal', 'Deaffy, R.A. Smith-Diesel', 375418, 0.99),
        (6, 'Put The Finger On You', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 205662, 0.99),
        (7, "Let's Get It Up", 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 233926, 0.99),
        (8, 'Inject The Venom', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 230831, 0.99),
        (9, 'Snowballed', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 203102, 0.99),
        (10, 'Evil Walks', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 263497, 0.99)
    ])

    c.execute('CREATE TABLE IF NOT EXISTS customers (customer_id INTEGER PRIMARY KEY, first_name TEXT, last_name TEXT, company TEXT, city TEXT, country TEXT, email TEXT)')
    c.executemany('INSERT OR IGNORE INTO customers VALUES (?, ?, ?, ?, ?, ?, ?)', [
        (1, 'Luís', 'Gonçalves', 'Embraer - Empresa Brasileira de Aeronáutica S.A.', 'São José dos Campos', 'Brazil', 'luisg@embraer.com.br'),
        (2, 'Leonie', 'Köhler', None, 'Stuttgart', 'Germany', 'leonekohler@surfeu.de'),
        (3, 'François', 'Tremblay', None, 'Montréal', 'Canada', 'ftremblay@gmail.com'),
        (4, 'Bjørn', 'Hansen', None, 'Oslo', 'Norway', 'bjorn.hansen@yahoo.no'),
        (5, 'František', 'Wichterlová', 'JetBrains s.r.o.', 'Prague', 'Czech Republic', 'frantisekw@jetbrains.com'),
        (6, 'Helena', 'Holý', None, 'Prague', 'Czech Republic', 'hholy@gmail.com'),
        (7, 'Astrid', 'Gruber', None, 'Vienne', 'Austria', 'astrid.gruber@apple.at'),
        (8, 'Daan', 'Peeters', None, 'Brussels', 'Belgium', 'daan_peeters@apple.be')
    ])

    c.execute('CREATE TABLE IF NOT EXISTS invoices (invoice_id INTEGER PRIMARY KEY, customer_id INTEGER, invoice_date TEXT, total REAL)')
    c.executemany('INSERT OR IGNORE INTO invoices VALUES (?, ?, ?, ?)', [
        (1, 2, '2025-01-01 00:00:00', 1.98),
        (2, 4, '2025-01-02 00:00:00', 3.96),
        (3, 8, '2025-01-03 00:00:00', 5.94),
        (4, 1, '2025-01-06 00:00:00', 8.91),
        (5, 3, '2025-01-11 00:00:00', 13.86),
        (6, 5, '2025-01-19 00:00:00', 0.99),
        (7, 7, '2025-01-27 00:00:00', 1.98),
        (8, 6, '2025-02-02 00:00:00', 1.98)
    ])

    c.execute('CREATE TABLE IF NOT EXISTS invoice_items (invoice_line_id INTEGER PRIMARY KEY, invoice_id INTEGER, track_id INTEGER, unit_price REAL, quantity INTEGER)')
    c.executemany('INSERT OR IGNORE INTO invoice_items VALUES (?, ?, ?, ?, ?)', [
        (1, 1, 2, 0.99, 1), (2, 1, 4, 0.99, 1),
        (3, 2, 6, 0.99, 1), (4, 2, 8, 0.99, 1),
        (5, 3, 1, 0.99, 1), (6, 3, 3, 0.99, 1),
        (7, 4, 5, 0.99, 1), (8, 4, 7, 0.99, 1),
        (9, 5, 9, 0.99, 1), (10, 5, 10, 0.99, 1)
    ])

    conn.commit()
    conn.close()

def create_northwind_db(db_path):
    os.makedirs(os.path.dirname(db_path), exist_ok=True)
    conn = sqlite3.connect(db_path)
    c = conn.cursor()

    c.execute('CREATE TABLE IF NOT EXISTS categories (category_id INTEGER PRIMARY KEY, category_name TEXT, description TEXT)')
    c.executemany('INSERT OR IGNORE INTO categories VALUES (?, ?, ?)', [
        (1, 'Beverages', 'Soft drinks, coffees, teas, beers, and ales'),
        (2, 'Condiments', 'Sweet and savory sauces, relishes, spreads, and seasonings'),
        (3, 'Confections', 'Desserts, candies, and sweet breads'),
        (4, 'Dairy Products', 'Cheeses, butter, and milk'),
        (5, 'Grains/Cereals', 'Breads, crackers, pasta, and cereal'),
        (6, 'Meat/Poultry', 'Prepared meats'),
        (7, 'Produce', 'Dried fruit and bean curd'),
        (8, 'Seafood', 'Seaweed and fish')
    ])

    c.execute('CREATE TABLE IF NOT EXISTS products (product_id INTEGER PRIMARY KEY, product_name TEXT, category_id INTEGER, unit_price REAL, units_in_stock INTEGER)')
    c.executemany('INSERT OR IGNORE INTO products VALUES (?, ?, ?, ?, ?)', [
        (1, 'Chai', 1, 18.00, 39),
        (2, 'Chang', 1, 19.00, 17),
        (3, 'Aniseed Syrup', 2, 10.00, 13),
        (4, "Chef Anton's Cajun Seasoning", 2, 22.00, 53),
        (5, "Chef Anton's Gumbo Mix", 2, 21.35, 0),
        (6, "Grandma's Boysenberry Spread", 2, 25.00, 120),
        (7, "Uncle Bob's Organic Dried Pears", 7, 30.00, 15),
        (8, 'Northwoods Cranberry Sauce', 2, 40.00, 6),
        (9, 'Mishi Kobe Niku', 6, 97.00, 29),
        (10, 'Ikura', 8, 31.00, 31)
    ])

    c.execute('CREATE TABLE IF NOT EXISTS suppliers (supplier_id INTEGER PRIMARY KEY, company_name TEXT, contact_name TEXT, country TEXT)')
    c.executemany('INSERT OR IGNORE INTO suppliers VALUES (?, ?, ?, ?)', [
        (1, 'Exotic Liquids', 'Charlotte Cooper', 'UK'),
        (2, 'New Orleans Cajun Delights', 'Shelley Cain', 'USA'),
        (3, 'Grandma Kelly\'s Homestead', 'Regina Murphy', 'USA'),
        (4, 'Tokyo Traders', 'Yoshi Nagase', 'Japan')
    ])

    c.execute('CREATE TABLE IF NOT EXISTS orders (order_id INTEGER PRIMARY KEY, customer_id TEXT, order_date TEXT, freight REAL)')
    c.executemany('INSERT OR IGNORE INTO orders VALUES (?, ?, ?, ?)', [
        (10248, 'VINET', '2025-01-04', 32.38),
        (10249, 'TOMSP', '2025-01-05', 11.61),
        (10250, 'HANAR', '2025-01-08', 65.83),
        (10251, 'VICTE', '2025-01-09', 41.34)
    ])

    conn.commit()
    conn.close()

def create_ecommerce_db(db_path):
    os.makedirs(os.path.dirname(db_path), exist_ok=True)
    conn = sqlite3.connect(db_path)
    c = conn.cursor()

    c.execute('CREATE TABLE IF NOT EXISTS users (user_id INTEGER PRIMARY KEY, email TEXT, subscription_tier TEXT, country TEXT, lifetime_value REAL)')
    c.executemany('INSERT OR IGNORE INTO users VALUES (?, ?, ?, ?, ?)', [
        (101, 'user101@example.com', 'Enterprise', 'USA', 4250.00),
        (102, 'user102@example.com', 'Pro', 'Germany', 1280.50),
        (103, 'user103@example.com', 'Free', 'UK', 45.00),
        (104, 'user104@example.com', 'Pro', 'Canada', 890.00),
        (105, 'user105@example.com', 'Enterprise', 'Japan', 6100.00),
        (106, 'user106@example.com', 'Free', 'USA', 0.00)
    ])

    c.execute('CREATE TABLE IF NOT EXISTS sales_orders (order_id INTEGER PRIMARY KEY, user_id INTEGER, order_amount REAL, status TEXT, created_at TEXT)')
    c.executemany('INSERT OR IGNORE INTO sales_orders VALUES (?, ?, ?, ?, ?)', [
        (5001, 101, 1250.00, 'COMPLETED', '2025-01-10'),
        (5002, 101, 3000.00, 'COMPLETED', '2025-01-15'),
        (5003, 102, 450.00, 'COMPLETED', '2025-01-16'),
        (5004, 104, 890.00, 'PENDING', '2025-01-18'),
        (5005, 105, 6100.00, 'COMPLETED', '2025-01-20')
    ])

    c.execute('CREATE TABLE IF NOT EXISTS order_items (item_id INTEGER PRIMARY KEY, order_id INTEGER, product_sku TEXT, quantity INTEGER, price REAL)')
    c.executemany('INSERT OR IGNORE INTO order_items VALUES (?, ?, ?, ?, ?)', [
        (1, 5001, 'SKU-ENTERPRISE-ANNUAL', 1, 1250.00),
        (2, 5002, 'SKU-ADDON-SEATS', 10, 300.00),
        (3, 5003, 'SKU-PRO-MONTHLY', 3, 150.00),
        (4, 5004, 'SKU-PRO-ANNUAL', 1, 890.00),
        (5, 5005, 'SKU-CUSTOM-DEPLOY', 1, 6100.00)
    ])

    conn.commit()
    conn.close()

if __name__ == '__main__':
    base_dir = './data/templates'
    create_chinook_db(f'{base_dir}/chinook.db')
    create_northwind_db(f'{base_dir}/northwind.db')
    create_ecommerce_db(f'{base_dir}/ecommerce.db')
    print('All 3 pre-loaded SQLite template databases generated cleanly!')
