import { Box, Menu } from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconCopy } from '@tabler/icons-react';
import { useEffect, useState } from 'react';

import { coreClient } from '../../core/coreClient';
import { useMessages } from '../../i18n';
import { notifyError } from '../../utils/notify';

interface MenuPoint {
  x: number;
  y: number;
}

/**
 * Menu do botão direito sobre qualquer imagem do app (anexos no campo de mensagem, imagens das mensagens, a imagem
 * ampliada): **Copiar imagem**. A cópia é do Electron, pelo ponto clicado, e vale também para imagens de fora.
 */
export function ImageContextMenu() {
  const m = useMessages().app.imageMenu;
  const [point, setPoint] = useState<MenuPoint | null>(null);

  useEffect(() => {
    const openOnImage = (event: MouseEvent) => {
      if (!(event.target instanceof Element) || !event.target.closest('img')) return;
      event.preventDefault();
      setPoint({ x: event.clientX, y: event.clientY });
    };
    document.addEventListener('contextmenu', openOnImage);
    return () => document.removeEventListener('contextmenu', openOnImage);
  }, []);

  const copy = async () => {
    if (!point) return;
    try {
      await coreClient.copyImageAt(point.x, point.y);
      notifications.show({ color: 'teal', message: m.copied, autoClose: 1500 });
    } catch (error) {
      notifyError(m.copyFailed, error);
    }
  };

  return (
    <Menu opened={point !== null} onChange={(opened) => !opened && setPoint(null)} position="bottom-start" offset={2} withinPortal>
      <Menu.Target>
        <Box pos="fixed" left={point?.x ?? 0} top={point?.y ?? 0} w={0} h={0} aria-hidden />
      </Menu.Target>
      <Menu.Dropdown data-testid="image-context-menu">
        <Menu.Item leftSection={<IconCopy size={14} />} onClick={() => void copy()} data-testid="copy-image">
          {m.copy}
        </Menu.Item>
      </Menu.Dropdown>
    </Menu>
  );
}
