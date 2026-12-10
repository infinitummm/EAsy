import React from 'react';

interface P3rPanelProps {
  children: React.ReactNode;
  className?: string;
  variant?: 'default' | 'active' | 'danger' | 'dark' | 'white' | 'crimson';
  beveled?: boolean;
  skewed?: boolean;
}

export const P3rPanel: React.FC<P3rPanelProps> = ({
  children,
  className = '',
  variant = 'default',
  beveled = true,
  skewed = false,
}) => {
  const borderColor = {
    default: 'bg-[#1C54C7]',
    active: 'bg-[#1CE8FF]',
    danger: 'bg-[#FF1E56]',
    crimson: 'bg-[#FF1E56]',
    dark: 'bg-[#10327A]',
    white: 'bg-white',
  }[variant];

  const bgColor = {
    default: 'bg-[#04153B] text-[#F4F9FF]',
    active: 'bg-[#07235E] text-[#F4F9FF]',
    danger: 'bg-[#240612] text-[#F4F9FF]',
    crimson: 'bg-[#1E0713] text-[#F4F9FF]',
    dark: 'bg-[#031233] text-[#F4F9FF]',
    white: 'bg-white text-[#031233]',
  }[variant];

  const shadowClass = {
    default: 'p3r-shadow-hard',
    active: 'p3r-shadow-cyan',
    danger: 'p3r-shadow-crimson',
    crimson: 'p3r-shadow-crimson',
    dark: 'p3r-shadow-hard',
    white: 'p3r-shadow-blue',
  }[variant];

  const cutClass = beveled ? 'p3r-bevel' : '';
  const skewClass = skewed ? 'p3r-skew' : '';

  return (
    <div className={`relative p-[1.5px] ${borderColor} ${cutClass} ${skewClass} ${shadowClass} ${className}`}>
      <div className={`w-full h-full ${bgColor} ${cutClass} ${variant === 'white' ? '' : 'p3r-hatch'}`}>
        {skewed ? <div className="p3r-unskew">{children}</div> : children}
      </div>
    </div>
  );
};
