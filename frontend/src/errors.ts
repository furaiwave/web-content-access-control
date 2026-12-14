/** The services answer in English; the panel is in Ukrainian. */
const MESSAGES: Record<string, string> = {
  'wrong password': 'Невірний пароль',
  'too many attempts': 'Забагато спроб. Зачекайте хвилину.',
  unauthorized: 'Сеанс завершено. Увійдіть знову.',
  'backend unavailable': 'Сервіс фільтрації недоступний',
  'internal error': 'Внутрішня помилка сервера',
  'not found': 'Запис не знайдено. Оновіть сторінку.',
  'record conflicts with existing data': 'Такий запис уже існує або пов’язаний з ним запис видалено',
  'name must be 1-100 characters': 'Назва має містити від 1 до 100 символів',
  'pattern must not be empty': 'Шаблон не може бути порожнім',
  'keyword must be at least 3 characters': 'Ключове слово має містити щонайменше 3 символи',
  'keyword rules can only block': 'Правило за ключовим словом може лише блокувати',
  'allow rules cannot have a category': 'Дозволяюче правило не може мати категорію',
  'invalid IP address': 'Невірна IP-адреса',
  'only http and https URLs are supported': 'Підтримуються лише адреси http та https',
  'URL has no host': 'В адресі немає імені хоста',
}

const PREFIXES: [string, string][] = [
  ['invalid domain:', 'Невірний домен. Вкажіть лише ім’я, наприклад example.com, без http:// та шляху.'],
  ['invalid URL:', 'Невірна адреса'],
]

export function errorText(message: string | undefined, status: number): string {
  if (message) {
    const known = MESSAGES[message] ?? PREFIXES.find(([prefix]) => message.startsWith(prefix))?.[1]
    if (known) return known
  }
  return `Помилка ${status}`
}
