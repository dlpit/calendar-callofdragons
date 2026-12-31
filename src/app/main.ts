import '../styles/app.css';
import { mount } from 'svelte';
import { data } from '$lib/data.svelte';
import App from './App.svelte';

await data.init();
mount(App, { target: document.getElementById('app')! });
