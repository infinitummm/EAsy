import React from 'react';

interface P3rBadgeProps {
  label: string;
  variant?: 'green' | 'red' | 'blue' | 'yellow' | 'cyan' | 'neutral' | 'white' | 'crimson' | 'black';
  dot?: boolean;
  className?: string;
}

export const P3rBadge: React.FC<P3rBadgeProps> = ({
  label,
  variant = 'neutral',
  dot = true,
  className = '',
}) => {
  const styles = {
    green: {
      wrap: 'bg-[#031F18] text-[#00F0A8] border-[#00F0A8]/70',
      dot: 'bg-[#00F0A8]',
    },
    red: {
      wrap: 'bg-[#260612] text-[#FF4D79] border-[#FF1E56]/75',
      dot: 'bg-[#FF1E56]',
    },
    crimson: {
      wrap: 'bg-[#FF1E56] text-white border-white/80',
      dot: 'bg-white',
    },
    blue: {
      wrap: 'bg-[#072B7A] text-[#C6F8FF] border-[#1CE8FF]/65',
      dot: 'bg-[#1CE8FF]',
    },
    yellow: {
      wrap: 'bg-[#241A04] text-[#FFE277] border-[#FFE277]/70',
      dot: 'bg-[#FFE277]',
    },
    cyan: {
      wrap: 'bg-[#060911] text-[#1CE8FF] border-[#1CE8FF]',
      dot: 'bg-[#1CE8FF]',
    },
    white: {
      wrap: 'bg-white text-[#072B7A] border-white',
      dot: 'bg-[#FF1E56]',
    },
    black: {
      wrap: 'bg-[#060911] text-white border-[#1CE8FF]/60',
      dot: 'bg-[#FF1E56]',
    },
    neutral: {
      wrap: 'bg-[#060911] text-[#C6F8FF] border-[#1C54C7]',
      dot: 'bg-[#7DA8D6]',
    },
  }[variant];

  return (
    <span
      className={`inline-flex items-center px-2.5 py-0.5 text-[10px] font-black tracking-wider uppercase border transform -skew-x-[10deg] font-p3r-head shadow-[2px_2px_0px_#020818] ${styles.wrap} ${className}`}
    >
      <span className="transform skew-x-[10deg] inline-flex items-center space-x-1.5">
        {dot && <span className={`w-1.5 h-1.5 transform rotate-45 ${styles.dot}`} />}
        <span>{label}</span>
      </span>
    </span>
  );
};
