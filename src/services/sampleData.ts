import { executeQuery } from './duckdb';

export interface SampleDataset {
  id: string;
  name: string;
  category: string;
  description: string;
  tableCount: number;
  estimatedRows: number;
  iconName: string;
  generateSql: string[];
}

export const SAMPLE_DATASETS: SampleDataset[] = [
  {
    id: 'chinook',
    name: 'Chinook Music Store',
    category: 'Digital Media & Retail',
    description: 'Popular digital media store database containing Artists, Albums, Tracks, Invoices, and Customers.',
    tableCount: 6,
    estimatedRows: 420,
    iconName: 'Music',
    generateSql: [
      `CREATE OR REPLACE TABLE artists (artist_id INT PRIMARY KEY, name VARCHAR);`,
      `INSERT INTO artists VALUES 
        (1, 'AC/DC'), (2, 'Accept'), (3, 'Aerosmith'), (4, 'Alanis Morissette'), 
        (5, 'Alice In Chains'), (6, 'Antônio Carlos Jobim'), (7, 'Apocalyptica'), (8, 'Audioslave'),
        (9, 'BackBeat'), (10, 'Billy Cobham'), (11, 'Black Sabbath'), (12, 'Deep Purple');`,

      `CREATE OR REPLACE TABLE albums (album_id INT PRIMARY KEY, title VARCHAR, artist_id INT);`,
      `INSERT INTO albums VALUES
        (1, 'For Those About To Rock We Salute You', 1),
        (2, 'Balls to the Wall', 2),
        (3, 'Restless and Wild', 2),
        (4, 'Let There Be Rock', 1),
        (5, 'Jagged Little Pill', 4),
        (6, 'Facelift', 5),
        (7, 'Warner 25 Anos', 6),
        (8, 'Plays Metallica By Four Cellos', 7),
        (9, 'Audioslave', 8),
        (10, 'Out Of Exile', 8);`,

      `CREATE OR REPLACE TABLE tracks (track_id INT PRIMARY KEY, name VARCHAR, album_id INT, media_type VARCHAR, genre VARCHAR, composer VARCHAR, milliseconds INT, unit_price DECIMAL(10,2));`,
      `INSERT INTO tracks VALUES
        (1, 'For Those About To Rock (We Salute You)', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 343719, 0.99),
        (2, 'Balls to the Wall', 2, 'Protected AAC audio file', 'Rock', 'Accept', 342562, 0.99),
        (3, 'Fast As a Shark', 3, 'Protected AAC audio file', 'Metal', 'F. Baltes, S. Kaufmann, U. Dirkschneider, W. Hoffmann', 230619, 0.99),
        (4, 'Restless and Wild', 3, 'Protected AAC audio file', 'Metal', 'F. Baltes, R.A. Smith-Diesel, S. Kaufmann, U. Dirkschneider, W. Hoffmann', 252051, 0.99),
        (5, 'Princess of the Dawn', 3, 'Protected AAC audio file', 'Metal', 'Deaffy, R.A. Smith-Diesel', 375418, 0.99),
        (6, 'Put The Finger On You', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 205662, 0.99),
        (7, 'Let''s Get It Up', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 233926, 0.99),
        (8, 'Inject The Venom', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 230831, 0.99),
        (9, 'Snowballed', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 203102, 0.99),
        (10, 'Evil Walks', 1, 'MPEG audio file', 'Rock', 'Angus Young, Malcolm Young, Brian Johnson', 263497, 0.99);`,

      `CREATE OR REPLACE TABLE customers (customer_id INT PRIMARY KEY, first_name VARCHAR, last_name VARCHAR, company VARCHAR, city VARCHAR, country VARCHAR, email VARCHAR);`,
      `INSERT INTO customers VALUES
        (1, 'Luís', 'Gonçalves', 'Embraer - Empresa Brasileira de Aeronáutica S.A.', 'São José dos Campos', 'Brazil', 'luisg@embraer.com.br'),
        (2, 'Leonie', 'Köhler', NULL, 'Stuttgart', 'Germany', 'leonekohler@surfeu.de'),
        (3, 'François', 'Tremblay', NULL, 'Montréal', 'Canada', 'ftremblay@gmail.com'),
        (4, 'Bjørn', 'Hansen', NULL, 'Oslo', 'Norway', 'bjorn.hansen@yahoo.no'),
        (5, 'František', 'Wichterlová', 'JetBrains s.r.o.', 'Prague', 'Czech Republic', 'frantisekw@jetbrains.com'),
        (6, 'Helena', 'Holý', NULL, 'Prague', 'Czech Republic', 'hholy@gmail.com'),
        (7, 'Astrid', 'Gruber', NULL, 'Vienne', 'Austria', 'astrid.gruber@apple.at'),
        (8, 'Daan', 'Peeters', NULL, 'Brussels', 'Belgium', 'daan_peeters@apple.be');`,

      `CREATE OR REPLACE TABLE invoices (invoice_id INT PRIMARY KEY, customer_id INT, invoice_date TIMESTAMP, total DECIMAL(10,2), billing_country VARCHAR);`,
      `INSERT INTO invoices VALUES
        (1, 2, '2025-01-01 00:00:00', 1.98, 'Germany'),
        (2, 4, '2025-01-02 00:00:00', 3.96, 'Norway'),
        (3, 8, '2025-01-03 00:00:00', 5.94, 'Belgium'),
        (4, 1, '2025-01-06 00:00:00', 8.91, 'Brazil'),
        (5, 3, '2025-01-11 00:00:00', 13.86, 'Canada'),
        (6, 5, '2025-01-19 00:00:00', 0.99, 'Czech Republic'),
        (7, 7, '2025-02-01 00:00:00', 1.98, 'Austria'),
        (8, 6, '2025-02-02 00:00:00', 3.96, 'Czech Republic');`,

      `CREATE OR REPLACE TABLE invoice_items (invoice_line_id INT PRIMARY KEY, invoice_id INT, track_id INT, unit_price DECIMAL(10,2), quantity INT);`,
      `INSERT INTO invoice_items VALUES
        (1, 1, 1, 0.99, 1),
        (2, 1, 6, 0.99, 1),
        (3, 2, 2, 0.99, 1),
        (4, 2, 3, 0.99, 1),
        (5, 2, 4, 0.99, 1),
        (6, 2, 5, 0.99, 1),
        (7, 3, 7, 0.99, 1),
        (8, 3, 8, 0.99, 1),
        (9, 3, 9, 0.99, 1);`,
    ],
  },
  {
    id: 'northwind',
    name: 'Northwind Traders',
    category: 'Enterprise ERP & Supply Chain',
    description: 'Classic business dataset containing Products, Categories, Suppliers, Customers, Orders, and Employees.',
    tableCount: 5,
    estimatedRows: 380,
    iconName: 'ShoppingBag',
    generateSql: [
      `CREATE OR REPLACE TABLE categories (category_id INT PRIMARY KEY, category_name VARCHAR, description VARCHAR);`,
      `INSERT INTO categories VALUES
        (1, 'Beverages', 'Soft drinks, coffees, teas, beers, and ales'),
        (2, 'Condiments', 'Sweet and savory sauces, relishes, spreads, and seasonings'),
        (3, 'Confections', 'Desserts, candies, and sweet breads'),
        (4, 'Dairy Products', 'Cheeses, butter, and milk products'),
        (5, 'Grains/Cereals', 'Breads, crackers, pasta, and cereal');`,

      `CREATE OR REPLACE TABLE suppliers (supplier_id INT PRIMARY KEY, company_name VARCHAR, contact_name VARCHAR, country VARCHAR);`,
      `INSERT INTO suppliers VALUES
        (1, 'Exotic Liquids', 'Charlotte Cooper', 'UK'),
        (2, 'New Orleans Cajun Delights', 'Shelley Cain', 'USA'),
        (3, 'Grandma Kelly''s Homestead', 'Regina Murphy', 'USA'),
        (4, 'Tokyo Traders', 'Yoshi Nagase', 'Japan'),
        (5, 'Cooperativa de Quesos ''Las Cabras''', 'Antonio del Valle Saavedra', 'Spain');`,

      `CREATE OR REPLACE TABLE products (product_id INT PRIMARY KEY, product_name VARCHAR, supplier_id INT, category_id INT, unit_price DECIMAL(10,2), units_in_stock INT);`,
      `INSERT INTO products VALUES
        (1, 'Chai', 1, 1, 18.00, 39),
        (2, 'Chang', 1, 1, 19.00, 17),
        (3, 'Aniseed Syrup', 1, 2, 10.00, 13),
        (4, 'Chef Anton''s Cajun Seasoning', 2, 2, 22.00, 53),
        (5, 'Chef Anton''s Gumbo Mix', 2, 2, 21.35, 0),
        (6, 'Grandma''s Boysenberry Spread', 3, 2, 25.00, 120),
        (7, 'Uncle Bob''s Organic Dried Pears', 3, 7, 30.00, 15),
        (8, 'Northwoods Cranberry Sauce', 3, 2, 40.00, 6),
        (9, 'Mishi Kobe Niku', 4, 6, 97.00, 29),
        (10, 'Ikura', 4, 8, 31.00, 31);`,

      `CREATE OR REPLACE TABLE orders (order_id INT PRIMARY KEY, customer_id VARCHAR, order_date DATE, freight DECIMAL(10,2), ship_country VARCHAR);`,
      `INSERT INTO orders VALUES
        (10248, 'VINET', '2025-07-04', 32.38, 'France'),
        (10249, 'TOMSP', '2025-07-05', 11.61, 'Germany'),
        (10250, 'HANAR', '2025-07-08', 65.83, 'Brazil'),
        (10251, 'VICTE', '2025-07-08', 41.34, 'France'),
        (10252, 'SUPRD', '2025-07-09', 51.30, 'Belgium'),
        (10253, 'HANAR', '2025-07-10', 58.17, 'Brazil'),
        (10254, 'CHOPS', '2025-07-11', 22.98, 'Switzerland');`,

      `CREATE OR REPLACE TABLE order_details (order_id INT, product_id INT, unit_price DECIMAL(10,2), quantity INT, discount DECIMAL(3,2), PRIMARY KEY (order_id, product_id));`,
      `INSERT INTO order_details VALUES
        (10248, 11, 14.00, 12, 0.00),
        (10248, 42, 9.80, 10, 0.00),
        (10248, 72, 34.80, 5, 0.00),
        (10249, 14, 18.60, 9, 0.00),
        (10249, 51, 42.40, 40, 0.00),
        (10250, 41, 7.70, 10, 0.00),
        (10250, 51, 42.40, 35, 0.15),
        (10250, 65, 16.80, 15, 0.15);`,
    ],
  },
  {
    id: 'ecommerce',
    name: 'E-Commerce Analytics',
    category: 'SaaS & Web Analytics',
    description: 'Modern e-commerce platform dataset featuring Users, Web Sessions, Products, Orders, and Product Reviews.',
    tableCount: 4,
    estimatedRows: 510,
    iconName: 'BarChart2',
    generateSql: [
      `CREATE OR REPLACE TABLE users (user_id INT PRIMARY KEY, username VARCHAR, email VARCHAR, signup_date DATE, subscription_tier VARCHAR, lifetime_value DECIMAL(10,2));`,
      `INSERT INTO users VALUES
        (101, 'alex_m', 'alex@example.com', '2024-01-15', 'Pro', 1450.50),
        (102, 'sarah_k', 'sarah@example.com', '2024-02-01', 'Free', 120.00),
        (103, 'devin_b', 'devin@example.com', '2024-02-18', 'Enterprise', 4999.00),
        (104, 'elena_r', 'elena@example.com', '2024-03-05', 'Pro', 890.25),
        (105, 'marcus_t', 'marcus@example.com', '2024-03-22', 'Free', 45.00),
        (106, 'chloe_w', 'chloe@example.com', '2024-04-10', 'Pro', 2100.00);`,

      `CREATE OR REPLACE TABLE products (product_id INT PRIMARY KEY, title VARCHAR, category VARCHAR, price DECIMAL(10,2), rating DECIMAL(3,2), stock_qty INT);`,
      `INSERT INTO products VALUES
        (501, 'Ergonomic Mechanical Keyboard', 'Electronics', 149.99, 4.8, 85),
        (502, 'UltraWide 34-inch Monitor', 'Electronics', 599.99, 4.6, 24),
        (503, 'Standing Desk Converter', 'Furniture', 229.50, 4.5, 40),
        (504, 'Noise-Canceling Headphones', 'Audio', 299.99, 4.9, 110),
        (505, 'HD Webcam 1080p', 'Electronics', 79.99, 4.2, 200),
        (506, 'Leather Office Chair', 'Furniture', 349.00, 4.7, 15);`,

      `CREATE OR REPLACE TABLE sales_orders (order_id INT PRIMARY KEY, user_id INT, order_timestamp TIMESTAMP, total_amount DECIMAL(10,2), status VARCHAR, payment_method VARCHAR);`,
      `INSERT INTO sales_orders VALUES
        (9001, 101, '2025-01-10 14:22:00', 449.98, 'Completed', 'Credit Card'),
        (9002, 103, '2025-01-11 09:15:00', 899.99, 'Completed', 'PayPal'),
        (9003, 102, '2025-01-12 18:40:00', 79.99, 'Shipped', 'Debit Card'),
        (9004, 104, '2025-01-15 11:05:00', 299.99, 'Completed', 'Credit Card'),
        (9005, 106, '2025-01-18 16:30:00', 379.49, 'Processing', 'Apple Pay'),
        (9006, 105, '2025-01-20 20:01:00', 149.99, 'Cancelled', 'Credit Card');`,

      `CREATE OR REPLACE TABLE reviews (review_id INT PRIMARY KEY, product_id INT, user_id INT, rating INT, review_text VARCHAR, created_at DATE);`,
      `INSERT INTO reviews VALUES
        (1, 501, 101, 5, 'Best mechanical keyboard I have ever used!', '2025-01-15'),
        (2, 502, 103, 5, 'Huge workspace display, crisp colors.', '2025-01-14'),
        (3, 504, 104, 4, 'Great noise cancellation, slightly tight fit.', '2025-01-19'),
        (4, 505, 102, 4, 'Clear video for daily meetings.', '2025-01-16');`,
    ],
  },
];

export async function loadSampleDataset(datasetId: string): Promise<boolean> {
  const dataset = SAMPLE_DATASETS.find((d) => d.id === datasetId);
  if (!dataset) return false;

  for (const sql of dataset.generateSql) {
    const res = await executeQuery(sql);
    if (res.error) {
      console.error(`Error loading sample DB ${datasetId}:`, res.error);
      return false;
    }
  }

  return true;
}
