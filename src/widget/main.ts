import '../styles/app.css';
import { mount } from 'svelte';
import { data } from '$lib/data.svelte';
import Widget from './Widget.svelte';

await data.init();
mount(Widget, { target: document.getElementById('app')! });
