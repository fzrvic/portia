export interface SampleDataset {
  id: string;
  name: string;
  category: string;
  description: string;
  tableCount: number;
  estimatedRows: number;
  iconName: string;
}

export const SAMPLE_DATASETS: SampleDataset[] = [
  {
    id: 'chinook',
    name: 'Chinook Music Store',
    category: 'Digital Media & Retail',
    description: 'A digital media store database with artists, albums, tracks, invoices, and customers.',
    tableCount: 6,
    estimatedRows: 420,
    iconName: 'Music',
  },
  {
    id: 'northwind',
    name: 'Northwind Traders',
    category: 'Enterprise ERP & Supply Chain',
    description: 'A retail and supply-chain database with products, categories, suppliers, and orders.',
    tableCount: 5,
    estimatedRows: 380,
    iconName: 'ShoppingBag',
  },
  {
    id: 'ecommerce',
    name: 'E-commerce Analytics',
    category: 'SaaS & Product Analytics',
    description: 'An e-commerce analytics database with users, orders, products, and reviews.',
    tableCount: 5,
    estimatedRows: 250,
    iconName: 'BarChart2',
  },
];
