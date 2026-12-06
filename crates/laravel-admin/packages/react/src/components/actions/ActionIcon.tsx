import { Icon } from '../../icons';

/** The action's icon from the `icons` registry; renders nothing for unknown names. */
export default function ActionIcon({ name, className = 'size-4' }: { name: string | null; className?: string }) {
    return <Icon name={name} className={`${className} shrink-0`} />;
}
