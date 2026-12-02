import React from 'react';

interface P3rPanelProps {
  children: React.ReactNode;
  className?: string;
  variant?: 'default' | 'active' | 'danger' | 'dark';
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
  // Border color based on variant
  const borderColor = {
    default: 'bg-[#184282]',
    active: 'bg-[#1CE8FF]',
    danger: 'bg-[#FF2352]',
    dark: 'bg-[#102952]',
  }[variant];

  // Background color
  const bgColor = {
    default: 'bg-[#061430]',
    active: 'bg-[#081D45]',
    danger: 'bg-[#210914]',
    dark: 'bg-[#020A1B]',
  }[variant];

  const cutClass = beveled ? 'p3r-bevel' : '';
  const skewClass = skewed ? 'p3r-skew' : '';

  return (
    <div className={`relative p-[1.5px] ${borderColor} ${cutClass} ${skewClass} p3r-shadow-hard ${className}`}>
      <div className={`w-full h-full ${bgColor} ${cutClass} p3r-hatch`}>
        {skewed ? <div className="p3r-unskew">{children}</div> : children}
      </div>
    </div>
  );
};
