import { create } from 'zustand';
import { persist } from 'zustand/middleware';

type UiState = {
  dark: boolean;
  leftOpen: boolean;
  rightOpen: boolean;
  toggleTheme: () => void;
  setLeftOpen: (open: boolean) => void;
  setRightOpen: (open: boolean) => void;
};

export const useUiStore = create<UiState>()(persist((set) => ({
  dark: false,
  leftOpen: true,
  rightOpen: true,
  toggleTheme: () => set(s => ({ dark: !s.dark })),
  setLeftOpen: leftOpen => set({ leftOpen }),
  setRightOpen: rightOpen => set({ rightOpen }),
}), { name: 'mailspace-ui', partialize: s => ({ dark: s.dark }) }));
