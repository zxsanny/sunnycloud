import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { json, problem, type Reply } from '../../tests/support/http';
import {
  GARAGE,
  LIST_URL,
  OFFICE,
  OLD,
  dataServer,
  gate,
  NEWEST_URL,
  gateUrl,
  overrideUrl,
  serve,
  useAdminSession,
} from './adminDataServersKit';
import AdminPage from './AdminPage.svelte';

useAdminSession();

describe('data servers: revoke and rotate (AC-3)', () => {
  const rowOf = (name: RegExp) => screen.findByRole('row', { name });

  function serveGarage(over: Record<string, Reply> = {}) {
    let revoked = false;
    return serve({
      [LIST_URL]: () =>
        json({
          items: [dataServer(GARAGE, 'Garage', revoked ? { state: 'revoked' } : {})],
        }),
      [NEWEST_URL]: json(gate(2, [])),
      [`DELETE /api/v1/admin/data-servers/${GARAGE}`]: () => {
        revoked = true;
        return new Response(null, { status: 204 });
      },
      [`POST /api/v1/admin/data-servers/${GARAGE}/token-rotations`]: new Response(null, {
        status: 204,
      }),
      ...over,
    });
  }

  it('asks first, says what revoke does, and calls nothing when cancelled', async () => {
    // Arrange
    const { calls } = serveGarage();
    render(AdminPage);
    await rowOf(/Garage/);

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Revoke Garage' }));

    // Assert
    const dialog = screen.getByRole('dialog');
    expect(dialog).toHaveTextContent('Its access and its database copying stop within seconds');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(calls.filter((call) => call.method === 'DELETE')).toHaveLength(0);
  });

  it('calls revoke once and shows the row as revoked without a reload', async () => {
    // Arrange
    const { calls } = serveGarage();
    render(AdminPage);
    await rowOf(/Garage/);
    await userEvent.click(screen.getByRole('button', { name: 'Revoke Garage' }));

    // Act
    await userEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: 'Revoke data server' }),
    );

    // Assert
    await waitFor(() =>
      expect(screen.getByRole('row', { name: /Garage/ })).toHaveTextContent('Revoked'),
    );
    expect(calls.filter((call) => call.method === 'DELETE')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Revoke Garage' })).not.toBeInTheDocument();
  });

  it('shows the route error of a refused revoke and keeps the row active', async () => {
    // Arrange
    serveGarage({
      [`DELETE /api/v1/admin/data-servers/${GARAGE}`]: problem(404, 'not_found'),
    });
    render(AdminPage);
    await rowOf(/Garage/);
    await userEvent.click(screen.getByRole('button', { name: 'Revoke Garage' }));

    // Act
    await userEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: 'Revoke data server' }),
    );

    // Assert
    expect(await screen.findByText('The data server was not changed.')).toBeInTheDocument();
    expect(screen.getByRole('row', { name: /Garage/ })).toHaveTextContent('Active');
  });

  it('asks before rotating, calls rotate once and says the new token arrives at the next connection', async () => {
    // Arrange
    const { calls } = serveGarage();
    render(AdminPage);
    await rowOf(/Garage/);

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Rotate token of Garage' }));
    const dialog = screen.getByRole('dialog');
    expect(dialog).toHaveTextContent('new token the next time it connects');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Rotate token' }));

    // Assert
    expect(await screen.findByText('Token rotated.')).toBeInTheDocument();
    expect(calls.filter((call) => call.method === 'POST')).toHaveLength(1);
  });

  it('shows the route error of a refused rotation', async () => {
    // Arrange
    serveGarage({
      [`POST /api/v1/admin/data-servers/${GARAGE}/token-rotations`]: problem(409, 'conflict'),
    });
    render(AdminPage);
    await rowOf(/Garage/);
    await userEvent.click(screen.getByRole('button', { name: 'Rotate token of Garage' }));

    // Act
    await userEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: 'Rotate token' }),
    );

    // Assert
    expect(await screen.findByText('The data server was not changed.')).toBeInTheDocument();
    expect(screen.queryByText('Token rotated.')).not.toBeInTheDocument();
  });

  it('offers no action on a revoked data server and no rotation before it has joined', async () => {
    // Arrange
    serve({
      [LIST_URL]: json({
        items: [
          dataServer(OLD, 'Old disk', { state: 'revoked' }),
          dataServer(OFFICE, 'Office', { state: 'waiting_for_join' }),
        ],
      }),
      [NEWEST_URL]: json(gate(2, [])),
    });

    // Act
    render(AdminPage);

    // Assert
    await rowOf(/Old disk/);
    expect(screen.queryByRole('button', { name: 'Revoke Old disk' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Revoke Office' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Rotate token of/ })).not.toBeInTheDocument();
  });
});

describe('data servers: the master key gate (AC-4)', () => {
  const twoServers = () =>
    json({
      items: [
        dataServer(GARAGE, 'Garage', { confirmed_key_ids: [1, 2] }),
        dataServer(OFFICE, 'Office', { confirmed_key_ids: [1] }),
      ],
    });

  it('names the data servers that have not confirmed the newest key of the main server', async () => {
    // Arrange
    serve({ [LIST_URL]: twoServers(), [NEWEST_URL]: json(gate(2, [OFFICE])) });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByText('Key 2 is waiting for data servers.')).toBeInTheDocument();
    expect(screen.getByText(/Not confirmed yet by: Office\./)).toBeInTheDocument();
  });

  it('names every server missing a new key that no data server has confirmed yet', async () => {
    // Arrange
    serve({ [LIST_URL]: twoServers(), [NEWEST_URL]: json(gate(3, [GARAGE, OFFICE])) });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByText('Key 3 is waiting for data servers.')).toBeInTheDocument();
    expect(screen.getByText(/Not confirmed yet by: Garage, Office\./)).toBeInTheDocument();
    expect(screen.getByLabelText('Master key id')).toHaveValue('3');
  });

  it('says no key is confirmed when the gate of the newest key could not be read', async () => {
    // Arrange
    serve({ [LIST_URL]: twoServers(), [NEWEST_URL]: problem(500, 'internal') });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByText('The key gate could not be read.')).toBeInTheDocument();
    expect(screen.queryByText(/is confirmed\./)).not.toBeInTheDocument();
  });

  it('makes no override call until the admin confirms the warning that names the servers', async () => {
    // Arrange
    const { calls } = serve({
      [LIST_URL]: twoServers(),
      [NEWEST_URL]: json(gate(2, [OFFICE])),
      [overrideUrl(2)]: json(gate(2, [OFFICE], true)),
    });
    render(AdminPage);
    await screen.findByText('Key 2 is waiting for data servers.');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Override…' }));

    // Assert
    const dialog = screen.getByRole('dialog');
    expect(dialog).toHaveTextContent('Office');
    expect(dialog).toHaveTextContent('"waiting for key"');
    expect(calls.filter((call) => call.method === 'PUT')).toHaveLength(0);

    // Act
    await userEvent.click(within(dialog).getByRole('button', { name: /Override for key 2/ }));

    // Assert
    expect(await screen.findByText('Key 2 was overridden.')).toBeInTheDocument();
    expect(calls.filter((call) => call.method === 'PUT')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Override…' })).not.toBeInTheDocument();
  });

  it('offers no override for a key every data server has confirmed', async () => {
    // Arrange
    serve({ [LIST_URL]: twoServers(), [NEWEST_URL]: json(gate(2, [])) });

    // Act
    render(AdminPage);

    // Assert
    expect(await screen.findByText('Key 2 is confirmed.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Override…' })).not.toBeInTheDocument();
  });

  it('reads the gate of the key the admin types', async () => {
    // Arrange
    serve({
      [LIST_URL]: twoServers(),
      [NEWEST_URL]: json(gate(2, [])),
      [gateUrl(3)]: json(gate(3, [GARAGE, OFFICE])),
    });
    render(AdminPage);
    await screen.findByText('Key 2 is confirmed.');

    // Act
    const field = screen.getByLabelText('Master key id');
    await userEvent.clear(field);
    await userEvent.type(field, '3');
    await userEvent.click(screen.getByRole('button', { name: 'Check key' }));

    // Assert
    expect(await screen.findByText(/Not confirmed yet by: Garage, Office\./)).toBeInTheDocument();
  });

  it('shows an override the route refused', async () => {
    // Arrange
    serve({
      [LIST_URL]: twoServers(),
      [NEWEST_URL]: json(gate(2, [OFFICE])),
      [overrideUrl(2)]: problem(409, 'conflict'),
    });
    render(AdminPage);
    await screen.findByText('Key 2 is waiting for data servers.');
    await userEvent.click(screen.getByRole('button', { name: 'Override…' }));

    // Act
    await userEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', { name: /Override for key 2/ }),
    );

    // Assert
    expect(await screen.findByText('The key was not overridden.')).toBeInTheDocument();
    expect(screen.getByText('Key 2 is waiting for data servers.')).toBeInTheDocument();
  });
});
