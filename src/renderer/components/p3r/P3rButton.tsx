import React from 'react';

interface P3rButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'secondary' | 'cyan' | 'danger' | 'gold' | 'white' | 'crimson';
  size?: 'sm' | 'md' | 'lg';
  icon?: React.ReactNode;
  children: React.ReactNode;
}

export const P3rButton: React.FC<P3rButtonProps> = ({
  variant = 'primary',
  size = 'md',
  icon,
  children,
  className = '',
  disabled,
  ...props
}) => {
  const sizeStyles = {
    sm: 'px-3 py-1.5 text-xs',
    md: 'px-4 py-2 text-xs font-bold',
    lg: 'px-6 py-2.5 text-sm font-black',
  }[size];

  const variantStyles = {
    primary:
      'bg-[#0B4CD6] hover:bg-[#1963F5] active:bg-[#0736A3] text-white p3r-shadow-hard border-l-4 border-[#1CE8FF]',
    cyan:
      'bg-white hover:bg-[#E3FBFF] active:bg-[#C6F8FF] text-[#072B7A] font-black shadow-[4px_4px_0px_#1CE8FF] border-l-4 border-[#FF1E56]',
    white:
      'bg-white hover:bg-[#F0F7FF] active:bg-[#DCEBFF] text-[#031233] font-black shadow-[4px_4px_0px_#0B4CD6] border-l-4 border-[#FF1E56]',
    secondary:
      'bg-[#041438] hover:bg-[#092766] active:bg-[#03102B] text-[#E6F4FF] hover:text-white border border-[#1C54C7] hover:border-[#1CE8FF] p3r-shadow-hard',
    danger:
      'bg-[#FF1E56] hover:bg-[#FF3B6B] active:bg-[#D40F40] text-white shadow-[4px_4px_0px_#020818] border-l-4 border-white',
    crimson:
      'bg-[#FF1E56] hover:bg-[#FF3B6B] active:bg-[#D40F40] text-white shadow-[4px_4px_0px_#FFFFFF] border-l-4 border-[#060911]',
    gold:
      'bg-[#FFE277] hover:bg-[#FFEC9E] active:bg-[#E6C54D] text-[#031233] font-black p3r-shadow-hard border-l-4 border-white',
  }[variant];

  return (
    <button
      disabled={disabled}
      className={`relative inline-flex items-center justify-center tracking-wider uppercase transition-transform duration-150 transform -skew-x-[10deg] hover:-translate-y-0.5 active:translate-y-0 disabled:opacity-40 disabled:cursor-not-allowed disabled:transform-none cursor-pointer font-p3r-head ${sizeStyles} ${variantStyles} ${className}`}
      {...props}
    >
      <span className="transform skew-x-[10deg] inline-flex items-center space-x-2">
        {icon && <span className="shrink-0">{icon}</span>}
        <span>{children}</span>
      </span>
    </button>
  );
};
