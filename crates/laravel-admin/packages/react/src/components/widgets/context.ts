import { createContext } from 'react';

/** The name of the Inertia prop that holds the widgets being rendered, so a table widget can reload just that prop. */
export const WidgetsPropContext = createContext('widgets');
