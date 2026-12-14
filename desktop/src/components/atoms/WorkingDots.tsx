import classes from './WorkingDots.module.css';

/** Três pontos que sobem e acendem em sequência: a IA está trabalhando. */
export function WorkingDots() {
  return (
    <span className={classes.dots} aria-hidden="true">
      <span />
      <span />
      <span />
    </span>
  );
}
