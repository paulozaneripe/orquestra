import { Box } from '@mantine/core';
import type { CSSProperties, ReactNode } from 'react';

import { SIDEBAR_WIDTH } from '../../config/layout';
import { useSidebarResize } from '../../hooks/useSidebarResize';
import { useMessages } from '../../i18n';
import classes from './AppLayout.module.css';

interface AppLayoutProps {
  sidebar: ReactNode;
  isSidebarOpen: boolean;
  sidebarWidth: number;
  onSidebarResize: (width: number) => void;
  children: ReactNode;
}

/** Estrutura base: barra lateral recolhível e redimensionável pela borda + área principal. */
export function AppLayout({ sidebar, isSidebarOpen, sidebarWidth, onSidebarResize, children }: AppLayoutProps) {
  const m = useMessages();
  const { width, isResizing, handleProps } = useSidebarResize(sidebarWidth, onSidebarResize);
  return (
    <Box className={classes.root} data-resizing={isResizing || undefined} style={{ '--sidebar-width': `${width}px` } as CSSProperties}>
      <Box className={classes.sidebar} data-open={isSidebarOpen || undefined} aria-hidden={!isSidebarOpen}>
        <Box className={classes.sidebarInner}>{sidebar}</Box>
      </Box>
      {isSidebarOpen && (
        <div
          className={`${classes.resizeHandle} no-drag`}
          role="separator"
          aria-orientation="vertical"
          aria-label={m.chat.layout.resizeSidebar}
          aria-valuemin={SIDEBAR_WIDTH.min}
          aria-valuemax={SIDEBAR_WIDTH.max}
          aria-valuenow={width}
          tabIndex={0}
          data-testid="sidebar-resize-handle"
          {...handleProps}
        />
      )}
      <Box component="main" className={classes.main}>
        {children}
      </Box>
    </Box>
  );
}
