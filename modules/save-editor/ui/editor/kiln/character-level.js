import { useContext } from 'react';
import { SaveContext } from '../../api/hooks';
export const VANILLA_LEVEL_CAP = 50;
export function useCharacterLevelCap() {
  const snapshot = useContext(SaveContext);
  const cap = snapshot?.saveTools?.levelCap;
  return Number.isInteger(cap) && cap >= 1 ? cap : VANILLA_LEVEL_CAP;
}
