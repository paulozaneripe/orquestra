import { Avatar, type AvatarProps } from '@mantine/core';

import { userInitial } from '../../utils/userProfile';

interface UserAvatarProps extends Omit<AvatarProps, 'color' | 'variant' | 'children'> {
  name: string;
  color: string;
}

/** Avatar de quem usa o Orquestra: a inicial do nome sobre a cor escolhida. */
export function UserAvatar({ name, color, size = 32, ...props }: UserAvatarProps) {
  return (
    // Letra sempre branca: a paleta já tem contraste para ela, e o autoContrast do tema a deixaria preta nas cores claras.
    <Avatar radius="xl" size={size} color={color} variant="filled" autoContrast={false} {...props}>
      {userInitial(name) || '?'}
    </Avatar>
  );
}
