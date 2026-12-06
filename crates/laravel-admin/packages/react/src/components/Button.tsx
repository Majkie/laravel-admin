import { Link } from '@inertiajs/react';
import type { ComponentProps } from 'react';
import { cn } from '../lib/utils';
import { buttonVariants } from './ui/button';

export type ButtonVariant = 'primary' | 'secondary' | 'danger' | 'ghost';
export type ButtonSize = 'default' | 'sm' | 'icon' | 'icon-sm';

const variants = {
    primary: 'default',
    secondary: 'outline',
    danger: 'destructive',
    ghost: 'ghost',
} as const;

export function buttonClasses(variant: ButtonVariant = 'primary', className = '', size: ButtonSize = 'default') {
    return cn(buttonVariants({ variant: variants[variant], size }), className);
}

interface ButtonProps extends ComponentProps<'button'> {
    variant?: ButtonVariant;
    size?: ButtonSize;
}

/** The admin's button: shadcn/ui's `Button` under the panel's own variant names. */
export default function Button({ variant = 'primary', size, className, type = 'button', ...props }: ButtonProps) {
    return <button type={type} className={buttonClasses(variant, className, size)} {...props} />;
}

interface ButtonLinkProps extends Omit<ComponentProps<typeof Link>, 'size'> {
    variant?: ButtonVariant;
    size?: ButtonSize;
}

export function ButtonLink({ variant = 'primary', size, className, ...props }: ButtonLinkProps) {
    return <Link className={buttonClasses(variant, className, size)} {...props} />;
}
