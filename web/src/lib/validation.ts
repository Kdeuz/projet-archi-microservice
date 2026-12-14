// Bornes de `contract.yaml` (`limits`). Syntaxe effaçable : `node --test` lit ce fichier.
export const USERNAME_MIN = 3;
export const USERNAME_MAX = 15;
export const PASSWORD_MIN = 4;
export const PASSWORD_MAX = 15;
export const AVATAR_MAX_BYTES = 2097152;

const USERNAME_CHARSET = /^[a-z0-9_.]+$/;

/** Longueur en caractères Unicode (scalaires), pas en unités UTF-16. */
export function length(value: string): number {
  return [...value].length;
}

export function usernameError(value: string): string | null {
  const n = length(value);
  if (n < USERNAME_MIN || n > USERNAME_MAX) {
    return `Le pseudo compte entre ${USERNAME_MIN} et ${USERNAME_MAX} caractères.`;
  }
  if (!USERNAME_CHARSET.test(value)) return 'Seuls a-z, 0-9, _ et . sont permis.';
  return null;
}

export function passwordError(value: string): string | null {
  const n = length(value);
  if (n < PASSWORD_MIN || n > PASSWORD_MAX) {
    return `Le mot de passe compte entre ${PASSWORD_MIN} et ${PASSWORD_MAX} caractères.`;
  }
  return null;
}

/** Un identifiant de connexion est une adresse s'il contient `@`. */
export function isEmail(value: string): boolean {
  return value.includes('@');
}

export function avatarSizeError(size: number): string | null {
  return size > AVATAR_MAX_BYTES ? 'L’image dépasse 2 Mo.' : null;
}
