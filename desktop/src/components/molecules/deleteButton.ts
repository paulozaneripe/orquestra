import classes from './deleteButton.module.css';

/**
 * Props de `Button` para excluir em dois passos (editores de agente e de fila): contorno vermelho de início e vermelho
 * cheio ao confirmar.
 */
export function deleteButtonProps(isConfirming: boolean) {
  return {
    variant: isConfirming ? 'filled' : 'outline',
    color: 'red',
    className: isConfirming ? undefined : classes.idle,
  } as const;
}
