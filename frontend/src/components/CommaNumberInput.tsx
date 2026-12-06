import React, { useState } from 'react';

interface CommaNumberInputProps {
  value: number;
  onChange: (val: number) => void;
  min?: number;
  max?: number;
  className?: string;
  ariaLabel?: string;
}

export const CommaNumberInput: React.FC<CommaNumberInputProps> = ({
  value,
  onChange,
  min,
  max,
  className,
  ariaLabel,
}) => {
  const [editingText, setEditingText] = useState<string | null>(null);

  const formatted = Number.isFinite(value)
    ? value.toLocaleString('en-US', { maximumFractionDigits: 2 })
    : '0';

  return (
    <input
      type="text"
      inputMode="decimal"
      aria-label={ariaLabel}
      value={editingText !== null ? editingText : formatted}
      onFocus={() => setEditingText(value === 0 ? '' : String(value))}
      onBlur={() => setEditingText(null)}
      onChange={(e) => {
        const raw = e.target.value.replace(/,/g, '');
        if (raw === '' || raw === '.') {
          setEditingText(e.target.value);
          onChange(0);
          return;
        }
        if (!/^\d*\.?\d*$/.test(raw)) return;
        let num = Number(raw);
        if (!Number.isFinite(num)) num = 0;
        let nextText = e.target.value;
        if (typeof min === 'number' && num < min) {
          num = min;
          nextText = String(min);
        }
        if (typeof max === 'number' && num > max) {
          num = max;
          nextText = String(max);
        }
        setEditingText(nextText);
        onChange(num);
      }}
      className={className}
    />
  );
};
