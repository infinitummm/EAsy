import React from 'react';

interface P3rBadgeProps {
  label: string;
  variant?: 'green' | 'red' | 'blue' | 'yellow' | 'cyan' | 'neutral';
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
      wrap: 'bg-[#00E676]/12 text-[#00E676] border-[#00E676]/45',
      dot: 'bg-[#00E676]',
    },
    red: {
      wrap: 'bg-[#FF2352]/12 text-[#FF5C7C] border-[#FF2352]/50',
      dot: 'bg-[#FF2352]',
    },
    blue: {
      wrap: 'bg-[#0B5CFF]/20 text-[#89C2FF] border-[#0B5CFF]/55',
      dot: 'bg-[#0B5CFF]',
    },
    yellow: {
      wrap: 'bg-[#FFE277]/12 text-[#FFE277] border-[#FFE277]/45',
      dot: 'bg-[#FFE277]',
    },
    cyan: {
      wrap: 'bg-[#1CE8FF]/15 text-[#1CE8FF] border-[#1CE8FF]/50',
      dot: 'bg-[#1CE8FF]',
    },
    neutral: {
      wrap: 'bg-[#081736] text-[#89A8CC] border-[#184282]',
      dot: 'bg-[#89A8CC]',
    },
  }[variant];

  return (
    <span
      className={`inline-flex items-center px-2.5 py-0.5 text-[10px] font-black tracking-wider uppercase border transform -skew-x-10 font-p3r-head ${styles.wrap} ${className}`}
    >
      <span className="transform skew-x-10 inline-flex items-center space-x-1.5">
        {dot && <span className={`w-1.5 h-1.5 transform rotate-45 ${styles.dot}`} />}
        <span>{label}</span>
      </span>
    </span>
  );
};
