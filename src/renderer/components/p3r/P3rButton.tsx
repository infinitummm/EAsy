import React from 'react';

interface P3rButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: 'primary' | 'secondary' | 'cyan' | 'danger' | 'gold';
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
      'bg-[#0B5CFF] hover:bg-[#196DFF] active:bg-[#0844C4] text-white p3r-shadow-blue border-l-2 border-white',
    cyan:
      'bg-gradient-to-r from-[#FFFFFF] via-[#C6F8FF] to-[#1CE8FF] hover:from-[#FFFFFF] hover:to-[#5DF4FF] text-[#020A1B] font-black p3r-shadow-blue border-l-4 border-[#0B5CFF]',
    secondary:
      'bg-[#061430] hover:bg-[#0D234D] active:bg-[#08193A] text-[#C6F8FF] hover:text-white border border-[#184282] hover:border-[#1CE8FF] p3r-shadow-hard',
    danger:
      'bg-[#FF2352] hover:bg-[#FF3E67] active:bg-[#CC113B] text-white p3r-shadow-crimson border-l-2 border-white',
    gold:
      'bg-[#FFE277] hover:bg-[#FFEA9C] active:bg-[#E6C54D] text-[#020A1B] font-black p3r-shadow-hard border-l-2 border-white',
  }[variant];

  return (
    <button
      disabled={disabled}
      className={`relative inline-flex items-center justify-center tracking-wider uppercase transition-all duration-150 transform -skew-x-10 hover:-translate-y-0.5 active:translate-y-0 disabled:opacity-40 disabled:cursor-not-allowed disabled:transform-none cursor-pointer font-p3r-head ${sizeStyles} ${variantStyles} ${className}`}
      {...props}
    >
      <span className="transform skew-x-10 inline-flex items-center space-x-2">
        {icon && <span className="shrink-0">{icon}</span>}
        <span>{children}</span>
      </span>
    </button>
  );
};
