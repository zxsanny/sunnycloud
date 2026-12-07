import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { json, problem } from '../../tests/support/http';
import {
  GARAGE,
  LIST_URL,
  NEW,
  OFFICE,
  OLD,
  dataServer,
  gate,
  NEWEST_URL,
  serve,
  useAdminSession,
} from './adminDataServersKit';
import AdminPage from './AdminPage.svelte';

useAdminSession();

describe('data servers: the join code is shown once (AC-1)', () => {
  const JOIN_CODE = 'jc-ONLY-ONCE-0001';
  const ADD_URL = 'POST /api/v1/admin/data-servers';
  const added = () =>
    json({ id: NEW, join_code: JOIN_CODE, join_code_expires_at: '2026-12-06T10:30:00Z' }, 201);

  async function addGarage() {
    await screen.findByText('No data servers yet');
    await userEvent.type(screen.getByLabelText('Data server name'), 'Garage');
    await userEvent.click(screen.getByRole('button', { name: 'Add data server' }));
    await screen.findByTestId('join-code');
  }

  it('shows the code with its expiry, a copy of exactly it and the setup text, and sends the typed name', async () => {
    // Arrange
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    const { calls } = serve({ [LIST_URL]: json({ items: [] }), [ADD_URL]: added() });
    render(AdminPage);

    // Act
    await addGarage();
    await userEvent.click(screen.getByRole('button', { name: 'Copy join code' }));

    // Assert
    expect(screen.getByTestId('join-code')).toHaveTextContent(JOIN_CODE);
    expect(writeText).toHaveBeenCalledWith(JOIN_CODE);
    expect(screen.getByText(/expires .*Dec 2026/)).toBeInTheDocument();
    expect(screen.getByText(/Give this to the new server's setup/)).toBeInTheDocument();
    expect(calls.find((call) => call.method === 'POST')?.body).toEqual({ name: 'Garage' });
  });

  it('hides the code for good once it is closed', async () => {
    // Arrange
    serve({ [LIST_URL]: json({ items: [] }), [ADD_URL]: added() });
    render(AdminPage);
    await addGarage();

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(screen.queryByText(JOIN_CODE)).not.toBeInTheDocument();
  });

  it('does not show the code again after leaving the tab and coming back', async () => {
    // Arrange
    serve({ [LIST_URL]: json({ items: [] }), [ADD_URL]: added() });
    render(AdminPage);
    await addGarage();

    // Act
    await userEvent.click(screen.getByRole('tab', { name: 'Users' }));
    await userEvent.click(await screen.findByRole('tab', { name: 'Data servers' }));

    // Assert
    await screen.findByLabelText('Data server name');
    expect(screen.queryByText(JOIN_CODE)).not.toBeInTheDocument();
  });

  it('does not show the code after the page is rendered again, as after a reload', async () => {
    // Arrange
    serve({ [LIST_URL]: json({ items: [] }), [ADD_URL]: added() });
    const first = render(AdminPage);
    await addGarage();
    first.unmount();

    // Act
    render(AdminPage);

    // Assert
    await screen.findByLabelText('Data server name');
    expect(screen.queryByText(JOIN_CODE)).not.toBeInTheDocument();
  });

  it('keeps the code out of browser storage, the address and the console', async () => {
    // Arrange
    const logs = [
      vi.spyOn(console, 'log'),
      vi.spyOn(console, 'info'),
      vi.spyOn(console, 'warn'),
      vi.spyOn(console, 'error'),
    ];
    const { calls } = serve({ [LIST_URL]: json({ items: [] }), [ADD_URL]: added() });
    render(AdminPage);

    // Act
    await addGarage();

    // Assert
    expect(localStorage).toHaveLength(0);
    expect(sessionStorage).toHaveLength(0);
    expect(window.location.href).not.toContain(JOIN_CODE);
    expect(logs.flatMap((spy) => spy.mock.calls).join(' ')).not.toContain(JOIN_CODE);
    expect(calls.every((call) => !call.url.href.includes(JOIN_CODE))).toBe(true);
  });

  it('shows a refused name under the field and no code', async () => {
    // Arrange
    serve({
      [LIST_URL]: json({ items: [] }),
      [ADD_URL]: problem(422, 'invalid_name'),
    });
    render(AdminPage);
    await screen.findByText('No data servers yet');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Add data server' }));

    // Assert
    expect(await screen.findByText(/name of 1 to 100 characters/)).toBeInTheDocument();
    expect(screen.queryByTestId('join-code')).not.toBeInTheDocument();
  });
});

describe('data servers: the list (AC-2)', () => {
  it('lists each data server with its state, last contact and confirmed key ids', async () => {
    // Arrange
    serve({
      [LIST_URL]: json({
        items: [
          dataServer(GARAGE, 'Garage', { confirmed_key_ids: [1, 2] }),
          dataServer(OFFICE, 'Office', {
            state: 'waiting_for_join',
            last_contact_at: null,
            confirmed_key_ids: [],
          }),
          dataServer(OLD, 'Old disk', { state: 'revoked', confirmed_key_ids: [1] }),
        ],
      }),
      [NEWEST_URL]: json(gate(2, [])),
    });

    // Act
    render(AdminPage);

    // Assert
    const garage = await screen.findByRole('row', { name: /Garage/ });
    expect(garage).toHaveTextContent('Active');
    expect(garage).toHaveTextContent(/Dec 2026/);
    expect(garage).toHaveTextContent('1, 2');
    const office = screen.getByRole('row', { name: /Office/ });
    expect(office).toHaveTextContent('Waiting for join');
    expect(office).toHaveTextContent('Never');
    expect(office).toHaveTextContent('None');
    expect(screen.getByRole('row', { name: /Old disk/ })).toHaveTextContent('Revoked');
  });

  it('says a data server that needs a new enrolment must enrol again', async () => {
    // Arrange
    serve({
      [LIST_URL]: json({ items: [dataServer(GARAGE, 'Garage', { needs_new_enrolment: true })] }),
      [NEWEST_URL]: json(gate(2, [])),
    });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByRole('row', { name: /Garage/ })).toHaveTextContent(
      'Must enrol again',
    );
  });

  it('shows an empty state and no key gate when there are no data servers', async () => {
    // Arrange
    const { calls } = serve({ [LIST_URL]: json({ items: [] }) });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByText('No data servers yet')).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.queryByText('Master key')).not.toBeInTheDocument();
    expect(calls.filter((call) => call.url.pathname.includes('master-keys'))).toHaveLength(0);
  });

  it('reads the list once when the tab opens and shows a route error with a retry', async () => {
    // Arrange
    let reads = 0;
    const { calls } = serve({
      [LIST_URL]: () => (reads++ === 0 ? problem(403, 'forbidden') : json({ items: [] })),
    });

    // Act
    render(AdminPage);
    await screen.findByText('The data servers could not be loaded.');
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));

    // Assert
    expect(await screen.findByText('No data servers yet')).toBeInTheDocument();
    expect(
      calls.filter((call) => call.method === 'GET' && call.url.pathname.endsWith('data-servers')),
    ).toHaveLength(2);
  });
});
