/**
 * Returns YYYY-MM-DD in the user's local timezone (avoids UTC off-by-one-day before 07:00 ICT).
 */
export function todayLocalISO(date: Date = new Date()): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}
