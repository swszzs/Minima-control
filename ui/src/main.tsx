import React from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import './styles.css';

// 窗口不可见时暂停 CSS 动画，降低后台占用
const syncVisibility = () => {
  document.documentElement.classList.toggle('app-hidden', document.hidden);
};
document.addEventListener('visibilitychange', syncVisibility);
syncVisibility();

createRoot(document.getElementById('root')!).render(<App />);
