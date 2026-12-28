import { create } from 'zustand';
import { persist } from 'zustand/middleware';

type UiState = {
  dark: boolean;
  leftOpen: boolean;
  rightOpen: boolean;
  syncLimit: number;
  toggleTheme: () => void;
  setTheme: (dark: boolean) => void;
  setLeftOpen: (open: boolean) => void;
  setRightOpen: (open: boolean) => void;
  setSyncLimit: (limit: number) => void;
};

export const useUiStore = create<UiState>()(persist((set) => ({
  dark: false,
  leftOpen: true,
  rightOpen: true,
  syncLimit: 100,
  toggleTheme: () => set(s => ({ dark: !s.dark })),
  setTheme: dark => set({ dark }),
  setLeftOpen: leftOpen => set({ leftOpen }),
  setRightOpen: rightOpen => set({ rightOpen }),
  setSyncLimit: syncLimit => set({ syncLimit }),
}), { name: 'mailspace-ui', partialize: s => ({ dark: s.dark, leftOpen: s.leftOpen, rightOpen: s.rightOpen, syncLimit: s.syncLimit }) }));
